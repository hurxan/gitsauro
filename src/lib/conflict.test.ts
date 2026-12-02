import { test } from "node:test";
import assert from "node:assert/strict";
import { compose, hasMarkers, parseConflicts } from "./conflict.ts";

const FILE = "a\n<<<<<<< HEAD\nours\n||||||| base\norig\n=======\ntheirs\n>>>>>>> feat\nz\n<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> feat\n";

test("parses diff3 and merge style blocks", () => {
  const s = parseConflicts(FILE);
  assert.equal(s.length, 4);
  assert.deepEqual(s[1], { kind: "conflict", ours: "ours\n", base: "orig\n", theirs: "theirs\n", raw: s[1].kind === "conflict" ? s[1].raw : "", oursLabel: "HEAD", theirsLabel: "feat" });
  assert.equal(s[3].kind === "conflict" && s[3].base, null);
  assert.equal(compose(s, [null, null]), FILE, "unchosen blocks round-trip");
  assert.equal(compose(s, ["theirs", "both"]), "a\ntheirs\nz\nx\ny\n");
  assert.equal(hasMarkers(compose(s, ["ours", null])), true);
});

test("an unterminated marker stays text", () => {
  const t = "<<<<<<< not a conflict\nfoo\n";
  assert.deepEqual(parseConflicts(t), [{ kind: "text", text: t }]);
  assert.equal(hasMarkers("x\n======= \n"), false);
});
