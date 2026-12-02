import { test } from "node:test";
import assert from "node:assert/strict";
import { explainRefusal } from "./i18n.ts";

test("translates GitSauro's refusals and leaves unknown ones empty", () => {
  assert.equal(explainRefusal('invalid input: invalid branch name: "a b"'), "«a b» non è un nome di branch valido.");
  assert.match(explainRefusal('invalid input: a branch named "feature" exists, so "feature/x" can\'t be created: rename that branch first'), /Rinomina prima/);
  assert.equal(explainRefusal('invalid input: "big.bin" is too big to edit here'), "big.bin è più grande di 2 MB: modificalo con un altro programma.");
  assert.equal(explainRefusal("invalid input: something new"), "");
});
