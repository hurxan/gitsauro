// Run with: npm test (Node's built-in test runner, no dependencies).
import { test } from "node:test";
import assert from "node:assert/strict";
import { intraline, segments, splitRows } from "./diffview.ts";
import type { DiffLine } from "./types.ts";

const L = (kind: DiffLine["kind"], text: string): DiffLine => ({ kind, text, oldLine: null, newLine: null, noNewline: false });

test("intraline pairs dels with following adds and finds the changed middle", () => {
  const lines = [L("context", "x"), L("del", "let a = 1;"), L("add", "let a = 42;"), L("add", "extra")];
  const m = intraline(lines);
  assert.deepEqual(m.get(1), { pre: 8, post: 1 });
  assert.deepEqual(segments(lines[2].text, m.get(2)), ["let a = ", "42", ";"]);
  assert.equal(m.has(3), false, "unpaired add has no highlight");
  assert.equal(intraline([L("del", "abc"), L("add", "xyz")]).size, 0, "nothing shared");
});

test("splitRows aligns change runs side by side", () => {
  const lines = [L("context", "a"), L("del", "b"), L("del", "c"), L("add", "B"), L("context", "d")];
  assert.deepEqual(splitRows(lines), [
    { left: 0, right: 0 },
    { left: 1, right: 3 },
    { left: 2, right: null },
    { left: 4, right: 4 },
  ]);
});

test("intraline never splits an emoji", () => {
  const lines = [L("del", "x 😀"), L("add", "x 😁")];
  assert.deepEqual(segments(lines[1].text, intraline(lines).get(1)), ["x ", "😁", ""]);
});
