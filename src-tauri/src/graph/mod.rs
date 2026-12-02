//! Lane assignment for the commit graph.
//!
//! Commits arrive newest-first with every child before its parents (`--date-order`).
//! Each lane "expects" one commit id. Lanes never shift sideways; freed lanes are
//! reused, which keeps lines straight and the algorithm streaming (page by page).

use serde::Serialize;

/// Drawing instructions for one row. Every pair is `(lane, color)`.
#[derive(Debug, Default, Serialize, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct GraphRow {
    /// Lane of this commit's node.
    pub col: u16,
    pub color: u16,
    /// Lanes passing straight through the whole row.
    pub pass: Vec<(u16, u16)>,
    /// Lanes ending in this node: line from the top of `lane` to the node.
    pub into: Vec<(u16, u16)>,
    /// Lanes leaving this node: line from the node to the bottom of `lane`.
    pub out: Vec<(u16, u16)>,
}

#[derive(Debug, Clone)]
struct Lane {
    expects: String,
    color: u16,
}

/// Streaming lane allocator; keep one per history walk.
#[derive(Debug, Default)]
pub struct GraphBuilder {
    lanes: Vec<Option<Lane>>,
    next_color: u16,
}

impl GraphBuilder {
    /// Places `hash` (with `parents`, first parent first) and returns its row.
    pub fn push(&mut self, hash: &str, parents: &[String]) -> GraphRow {
        let expecting: Vec<usize> = self.lanes_expecting(hash);
        let col = match expecting.first() {
            Some(&c) => c,
            None => {
                let color = self.new_color();
                self.alloc(Lane {
                    expects: hash.to_string(),
                    color,
                })
            }
        };
        let color = self.color_at(col);
        let mut row = GraphRow {
            col: col as u16,
            color,
            ..Default::default()
        };

        // Lanes that are neither ending here nor this node pass straight through.
        for (i, lane) in self.lanes.iter().enumerate() {
            if let Some(l) = lane {
                if expecting.contains(&i) {
                    row.into.push((i as u16, l.color));
                } else if i != col {
                    row.pass.push((i as u16, l.color));
                }
            }
        }
        for &i in &expecting {
            if i != col {
                self.lanes[i] = None;
            }
        }

        // First parent continues in this lane; a root commit frees it.
        match parents.first() {
            Some(p) => {
                self.lanes[col] = Some(Lane {
                    expects: p.clone(),
                    color,
                });
                row.out.push((col as u16, color));
            }
            None => self.lanes[col] = None,
        }
        // Merge parents join an existing lane or open a new one.
        for p in parents.iter().skip(1) {
            let target = match self.lanes_expecting(p).first() {
                Some(&j) => j,
                None => {
                    let c = self.new_color();
                    self.alloc(Lane {
                        expects: p.clone(),
                        color: c,
                    })
                }
            };
            row.out.push((target as u16, self.color_at(target)));
        }
        while matches!(self.lanes.last(), Some(None)) {
            self.lanes.pop();
        }
        row
    }

    fn lanes_expecting(&self, hash: &str) -> Vec<usize> {
        self.lanes
            .iter()
            .enumerate()
            .filter(|(_, l)| l.as_ref().is_some_and(|l| l.expects == hash))
            .map(|(i, _)| i)
            .collect()
    }

    fn alloc(&mut self, lane: Lane) -> usize {
        match self.lanes.iter().position(Option::is_none) {
            Some(i) => {
                self.lanes[i] = Some(lane);
                i
            }
            None => {
                self.lanes.push(Some(lane));
                self.lanes.len() - 1
            }
        }
    }

    fn color_at(&self, i: usize) -> u16 {
        self.lanes[i].as_ref().map_or(0, |l| l.color)
    }

    fn new_color(&mut self) -> u16 {
        let c = self.next_color;
        self.next_color = self.next_color.wrapping_add(1);
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(history: &[(&str, &[&str])]) -> Vec<GraphRow> {
        let mut g = GraphBuilder::default();
        history
            .iter()
            .map(|(h, ps)| g.push(h, &ps.iter().map(|s| s.to_string()).collect::<Vec<_>>()))
            .collect()
    }

    fn cols(rows: &[GraphRow]) -> Vec<u16> {
        rows.iter().map(|r| r.col).collect()
    }

    #[test]
    fn linear_history_stays_in_lane_zero() {
        let rows = build(&[("c", &["b"]), ("b", &["a"]), ("a", &[])]);
        assert_eq!(cols(&rows), vec![0, 0, 0]);
        assert!(rows[2].out.is_empty(), "root has no outgoing line");
        assert_eq!(rows[1].into, vec![(0, 0)]);
    }

    #[test]
    fn branch_and_merge() {
        // m merges f into main; f and b both come from a.
        let rows = build(&[("m", &["b", "f"]), ("f", &["a"]), ("b", &["a"]), ("a", &[])]);
        assert_eq!(cols(&rows), vec![0, 1, 0, 0]);
        assert_eq!(
            rows[0].out.iter().map(|o| o.0).collect::<Vec<_>>(),
            vec![0, 1]
        );
        // f's row: main lane passes by.
        assert_eq!(
            rows[1].pass.iter().map(|p| p.0).collect::<Vec<_>>(),
            vec![0]
        );
        // a: both lanes converge.
        assert_eq!(
            rows[3].into.iter().map(|p| p.0).collect::<Vec<_>>(),
            vec![0, 1]
        );
        assert_ne!(
            rows[0].out[0].1, rows[0].out[1].1,
            "branch gets its own color"
        );
    }

    #[test]
    fn octopus_merge_opens_one_lane_per_parent() {
        let rows = build(&[
            ("o", &["a", "b", "c"]),
            ("c", &["r"]),
            ("b", &["r"]),
            ("a", &["r"]),
            ("r", &[]),
        ]);
        assert_eq!(rows[0].out.len(), 3);
        assert_eq!(cols(&rows), vec![0, 2, 1, 0, 0]);
        assert_eq!(rows[4].into.len(), 3);
    }

    #[test]
    fn orphan_branches_and_lane_reuse() {
        // Two unrelated roots, then a new tip reuses a freed lane.
        let rows = build(&[("x", &[]), ("y2", &["y1"]), ("y1", &[]), ("z", &[])]);
        assert_eq!(cols(&rows), vec![0, 0, 0, 0]);
        assert!(rows.iter().all(|r| r.pass.is_empty()));
    }

    #[test]
    fn two_tips_side_by_side() {
        let rows = build(&[("t1", &["a"]), ("t2", &["a"]), ("a", &[])]);
        assert_eq!(cols(&rows), vec![0, 1, 0]);
        assert_eq!(rows[1].pass, vec![(0, rows[0].color)]);
        assert_eq!(rows[2].into.len(), 2);
    }
}
