// Groups file paths into a folder tree, flattened into rows for rendering.

export type TreeRow<F> =
  | { kind: "dir"; path: string; name: string; depth: number; files: F[] }
  | { kind: "file"; file: F; name: string; depth: number };

interface Node<F> {
  dirs: Map<string, Node<F>>;
  files: { name: string; file: F }[];
}

/** Rows in display order; folders first, single-child folder chains merged ("a/b"). Collapsed folders hide their content. */
export function treeRows<F>(files: F[], pathOf: (f: F) => string, collapsed: Set<string> = new Set()): TreeRow<F>[] {
  const root: Node<F> = { dirs: new Map(), files: [] };
  for (const f of files) {
    const parts = pathOf(f).split("/");
    let n = root;
    for (const p of parts.slice(0, -1)) {
      if (!n.dirs.has(p)) n.dirs.set(p, { dirs: new Map(), files: [] });
      n = n.dirs.get(p)!;
    }
    n.files.push({ name: parts[parts.length - 1], file: f });
  }
  const all = (n: Node<F>): F[] => [...n.files.map((x) => x.file), ...[...n.dirs.values()].flatMap(all)];
  const out: TreeRow<F>[] = [];
  const walk = (n: Node<F>, prefix: string, depth: number) => {
    for (const [name0, child0] of [...n.dirs].sort(([a], [b]) => a.localeCompare(b))) {
      let [name, child] = [name0, child0];
      while (child.files.length === 0 && child.dirs.size === 1) {
        const [k, v] = [...child.dirs][0];
        [name, child] = [`${name}/${k}`, v];
      }
      const path = prefix + name;
      out.push({ kind: "dir", path, name, depth, files: all(child) });
      if (!collapsed.has(path)) walk(child, path + "/", depth + 1);
    }
    for (const { name, file } of [...n.files].sort((a, b) => a.name.localeCompare(b.name))) out.push({ kind: "file", file, name, depth });
  };
  walk(root, "", 0);
  return out;
}
