import { test } from "node:test";
import assert from "node:assert/strict";
import { treeRows } from "./tree.ts";

test("builds a compact folder tree", () => {
  const files = ["src/a/b/x.ts", "src/a/b/y.ts", "src/z.ts", "README.md"];
  const rows = treeRows(files, (f) => f).map((r) => `${"  ".repeat(r.depth)}${r.kind === "dir" ? r.name + "/" : r.name}`);
  assert.deepEqual(rows, ["src/", "  a/b/", "    x.ts", "    y.ts", "  z.ts", "README.md"]);
  const dir = treeRows(files, (f) => f).find((r) => r.kind === "dir" && r.path === "src/a/b");
  assert.deepEqual(dir?.kind === "dir" && dir.files, ["src/a/b/x.ts", "src/a/b/y.ts"]);
  assert.equal(treeRows(files, (f) => f, new Set(["src"])).length, 2, "collapsed folder hides its content");
});
