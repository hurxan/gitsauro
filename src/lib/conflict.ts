// Splits a file with conflict markers into plain text and conflict blocks.

export type Choice = "ours" | "theirs" | "both" | "bothTheirsFirst" | "base";

export type Segment =
  | { kind: "text"; text: string }
  | { kind: "conflict"; ours: string; base: string | null; theirs: string; raw: string; oursLabel: string; theirsLabel: string };

// shortcut: assumes the default marker size (7); a custom conflict-marker-size attribute isn't detected.
const OPEN = "<<<<<<<", BASE = "|||||||", MID = "=======", CLOSE = ">>>>>>>";
const isMarker = (line: string, m: string) => line.startsWith(m) && (line.length === 7 || /^[ \r\n]/.test(line.slice(7)));

/** Lines keep their line endings, so joining segments rebuilds the file exactly. */
export function parseConflicts(text: string): Segment[] {
  const lines = text.match(/[^\n]*\n|[^\n]+$/g) ?? [];
  const out: Segment[] = [];
  let plain = "";
  let i = 0;
  while (i < lines.length) {
    if (!isMarker(lines[i], OPEN)) {
      plain += lines[i++];
      continue;
    }
    // Find the whole block first; an unterminated one stays plain text.
    const start = i;
    let base: number | null = null, mid = -1, end = -1;
    for (let j = i + 1; j < lines.length; j++) {
      if (mid < 0 && base === null && isMarker(lines[j], BASE)) base = j;
      else if (mid < 0 && isMarker(lines[j], MID)) mid = j;
      else if (mid >= 0 && isMarker(lines[j], CLOSE)) { end = j; break; }
      else if (isMarker(lines[j], OPEN)) break;
    }
    if (mid < 0 || end < 0) {
      plain += lines[i++];
      continue;
    }
    if (plain) out.push({ kind: "text", text: plain });
    plain = "";
    const join = (a: number, b: number) => lines.slice(a, b).join("");
    out.push({
      kind: "conflict",
      ours: join(start + 1, base ?? mid),
      base: base === null ? null : join(base + 1, mid),
      theirs: join(mid + 1, end),
      raw: join(start, end + 1),
      oursLabel: lines[start].slice(8).trim(),
      theirsLabel: lines[end].slice(8).trim(),
    });
    i = end + 1;
  }
  if (plain) out.push({ kind: "text", text: plain });
  return out;
}

/** Text for one block; an unchosen block keeps its markers. */
export function pick(s: Extract<Segment, { kind: "conflict" }>, c: Choice | null): string {
  switch (c) {
    case "ours": return s.ours;
    case "theirs": return s.theirs;
    case "base": return s.base ?? "";
    case "both": return ensureNl(s.ours) + s.theirs;
    case "bothTheirsFirst": return ensureNl(s.theirs) + s.ours;
    default: return s.raw;
  }
}

const ensureNl = (t: string) => (t && !t.endsWith("\n") ? t + (t.includes("\r\n") ? "\r\n" : "\n") : t);

export function compose(segs: Segment[], choices: (Choice | null)[]): string {
  let k = 0;
  return segs.map((s) => (s.kind === "text" ? s.text : pick(s, choices[k++] ?? null))).join("");
}

export const hasMarkers = (text: string) => parseConflicts(text).some((s) => s.kind === "conflict");
