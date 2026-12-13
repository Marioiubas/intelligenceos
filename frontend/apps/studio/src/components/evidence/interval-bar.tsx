import { cn } from "@/lib/cn";
import type { Verdict } from "@/lib/services/schemas";

/**
 * Score, confidence interval and threshold on one 0–1 scale. This is the
 * evidence behind a pass or fail, so it gets drawn rather than summarised.
 */
export function IntervalBar({ score, low, high, threshold, verdict, className }: { score: number; low: number; high: number; threshold: number; verdict: Verdict; className?: string }) {
  const p = (v: number) => `${Math.max(0, Math.min(1, v)) * 100}%`;
  const tone = { pass: "bg-pass", fail: "bg-fail", inconclusive: "bg-inconclusive", info: "bg-info" }[verdict];
  return (
    <div className={cn("w-full", className)}>
      <div
        className="relative h-6"
        role="img"
        aria-label={`Score ${score.toFixed(3)}, 95% interval ${low.toFixed(3)} to ${high.toFixed(3)}, threshold ${threshold}`}
      >
        <div className="absolute inset-x-0 top-1/2 h-px -translate-y-1/2 bg-line" />
        {[0, 0.25, 0.5, 0.75, 1].map((t) => (
          <div key={t} className="absolute top-1/2 h-1.5 w-px -translate-y-1/2 bg-line-strong" style={{ left: p(t) }} />
        ))}
        <div className={cn("absolute top-1/2 h-2 -translate-y-1/2 rounded-full opacity-30", tone)} style={{ left: p(low), width: `calc(${p(high)} - ${p(low)})` }} />
        <div className={cn("absolute top-1/2 size-3 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-surface", tone)} style={{ left: p(score) }} />
        <div className="absolute inset-y-0 w-0 border-l border-dashed border-ink" style={{ left: p(threshold) }} />
      </div>
      <div className="relative h-4 text-2xs text-muted tabular-nums">
        <span className="absolute left-0">0</span>
        <span className="absolute -translate-x-1/2 text-ink" style={{ left: p(threshold) }}>
          ≥ {threshold}
        </span>
        <span className="absolute right-0">1</span>
      </div>
      <div className="text-xs text-ink-2 tabular-nums">
        {score.toFixed(3)} <span className="text-muted">[{low.toFixed(3)}, {high.toFixed(3)}]</span>
      </div>
    </div>
  );
}
