import { test } from "node:test";
import assert from "node:assert/strict";
import { serial } from "./serial.ts";

test("serial runs calls one at a time, in order, even after a failure", async () => {
  const log: string[] = [];
  const f = serial(async (name: string, ms: number) => {
    log.push(`start ${name}`);
    await new Promise((r) => setTimeout(r, ms));
    log.push(`end ${name}`);
    if (name === "b") throw new Error("b");
    return name;
  });
  const results = await Promise.allSettled([f("a", 30), f("b", 1), f("c", 1)]);
  assert.deepEqual(log, ["start a", "end a", "start b", "end b", "start c", "end c"]);
  assert.deepEqual(results.map((r) => r.status), ["fulfilled", "rejected", "fulfilled"]);
});
