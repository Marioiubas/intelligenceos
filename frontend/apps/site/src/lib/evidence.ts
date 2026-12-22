/**
 * The engine's verdict rule, ported from src/eval.rs so the page computes
 * what the product computes: a Wilson 95% interval, then
 *   fail          the upper bound is below the bar
 *   pass          the lower bound is at or above the bar, on enough samples
 *   inconclusive  anything else
 */
export type Verdict = "pass" | "inconclusive" | "fail";

const Z = 1.959963984540054;

export function wilson(k: number, n: number): { low: number; high: number } {
  if (n === 0) return { low: 0, high: 1 };
  const p = k / n;
  const z2 = Z * Z;
  const denom = 1 + z2 / n;
  const centre = p + z2 / (2 * n);
  const half = Z * Math.sqrt((p * (1 - p)) / n + z2 / (4 * n * n));
  return { low: Math.max(0, (centre - half) / denom), high: Math.min(1, (centre + half) / denom) };
}

export function verdict(n: number, ci: { low: number; high: number }, bar: number, minSamples: number): Verdict {
  if (ci.high < bar) return "fail";
  if (n >= minSamples && ci.low >= bar) return "pass";
  return "inconclusive";
}
