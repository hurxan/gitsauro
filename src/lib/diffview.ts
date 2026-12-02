// Pure helpers for rendering diffs: intra-line highlights and side-by-side rows.
import type { DiffLine } from "./types";

/** Unchanged prefix/suffix lengths of a changed line relative to its paired line. */
export type Intra = { pre: number; post: number };

const MAX_INTRA = 1000; // don't diff huge lines character by character

/**
 * Pairs each run of deletions with the run of additions that follows it (i-th with i-th)
 * and returns, per line index, how much of each line is shared with its partner.
 */
export function intraline(lines: DiffLine[]): Map<number, Intra> {
  const out = new Map<number, Intra>();
  let i = 0;
  while (i < lines.length) {
    if (lines[i].kind !== "del") {
      i++;
      continue;
    }
    const dels: number[] = [];
    while (i < lines.length && lines[i].kind === "del") dels.push(i++);
    const adds: number[] = [];
    while (i < lines.length && lines[i].kind === "add") adds.push(i++);
    for (let k = 0; k < Math.min(dels.length, adds.length); k++) {
      const a = lines[dels[k]].text;
      const b = lines[adds[k]].text;
      if (a.length > MAX_INTRA || b.length > MAX_INTRA) continue;
      let pre = 0;
      while (pre < a.length && pre < b.length && a[pre] === b[pre]) pre++;
      let post = 0;
      while (post < a.length - pre && post < b.length - pre && a[a.length - 1 - post] === b[b.length - 1 - post]) post++;
      // Only worth highlighting when the lines share something.
      // Never cut a surrogate pair (emoji) in half.
      if (pre > 0 && /[\uD800-\uDBFF]/.test(a[pre - 1])) pre--;
      if (post > 0 && /[\uDC00-\uDFFF]/.test(a[a.length - post])) post--;
      if (pre + post === 0) continue;
      out.set(dels[k], { pre, post });
      out.set(adds[k], { pre, post });
    }
  }
  return out;
}

/** Splits text into [before, changed, after] using an Intra. */
export function segments(text: string, intra: Intra | undefined): [string, string, string] {
  if (!intra) return [text, "", ""];
  return [text.slice(0, intra.pre), text.slice(intra.pre, text.length - intra.post), text.slice(text.length - intra.post)];
}

/** One row of the side-by-side view; numbers are indices into the hunk's lines. */
export type SplitRow = { left: number | null; right: number | null };

export function splitRows(lines: DiffLine[]): SplitRow[] {
  const rows: SplitRow[] = [];
  let i = 0;
  while (i < lines.length) {
    if (lines[i].kind === "context") {
      rows.push({ left: i, right: i });
      i++;
      continue;
    }
    const dels: number[] = [];
    while (i < lines.length && lines[i].kind === "del") dels.push(i++);
    const adds: number[] = [];
    while (i < lines.length && lines[i].kind === "add") adds.push(i++);
    for (let k = 0; k < Math.max(dels.length, adds.length); k++) {
      rows.push({ left: dels[k] ?? null, right: adds[k] ?? null });
    }
  }
  return rows;
}
