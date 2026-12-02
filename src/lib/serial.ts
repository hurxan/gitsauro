/** Wraps `fn` so each call starts only after the previous one settled: replies and
 *  backend side effects then happen in call order (e.g. a history reset can't land
 *  between a page request and its execution). */
export function serial<A extends unknown[], R>(fn: (...args: A) => Promise<R>): (...args: A) => Promise<R> {
  let last: Promise<unknown> = Promise.resolve();
  return (...args) => {
    const p = last.then(() => fn(...args));
    last = p.catch(() => {});
    return p;
  };
}
