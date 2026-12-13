/**
 * Reads a `model_evaluation` record's detail. Real intelos records nest the
 * numbers (result.ci, threshold, cost; see src/eval.rs); the demo records
 * use a flat shape. Both normalise to one view.
 */
export interface EvalView {
  metric: string;
  n: number;
  score: number;
  low: number;
  high: number;
  min_score: number;
  min_samples: number;
  p50_latency_ms: number | null;
  usd_per_request: number | null;
}

/* eslint-disable @typescript-eslint/no-explicit-any */
export function readEvaluation(detail: unknown): EvalView | null {
  const d = detail as any;
  if (!d || typeof d !== "object") return null;
  if (d.result && d.threshold) {
    return {
      metric: d.metric?.name ?? "score",
      n: d.result.n,
      score: d.result.score,
      low: d.result.ci?.low,
      high: d.result.ci?.high,
      min_score: d.threshold.min_score,
      min_samples: d.threshold.min_samples,
      p50_latency_ms: d.cost?.p50_latency_ms ?? null,
      usd_per_request: d.cost?.usd_per_request ?? null,
    };
  }
  if (typeof d.score === "number") {
    return {
      metric: d.metric,
      n: d.n,
      score: d.score,
      low: d.ci_low,
      high: d.ci_high,
      min_score: d.min_score,
      min_samples: d.min_samples,
      p50_latency_ms: d.p50_latency_ms ?? null,
      usd_per_request: d.usd_per_request ?? null,
    };
  }
  return null;
}
