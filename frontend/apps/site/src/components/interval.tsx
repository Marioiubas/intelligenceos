const TONE = {
  pass: { dot: "bg-pass", band: "bg-pass/30" },
  inconclusive: { dot: "bg-inconclusive", band: "bg-inconclusive/30" },
  fail: { dot: "bg-fail", band: "bg-fail/30" },
} as const;

/** A score with its 95% interval against a bar, on a 0 to 1 axis. The numbers sit beside it in the table. */
export function Interval({ verdict, score, low, high, bar }: { verdict: keyof typeof TONE; score: number; low: number; high: number; bar: number }) {
  const x = (v: number) => `${v * 100}%`;
  const t = TONE[verdict];
  return (
    <div data-anim="interval" data-score={score} className="relative h-6 min-w-[160px]" role="img" aria-label={`Score ${score}, interval ${low} to ${high}, bar ${bar}`}>
      <div data-part="axis" className="absolute inset-x-0 top-1/2 h-px bg-line-strong" />
      <div data-part="bar" className="absolute top-0 bottom-0 border-l border-dashed border-ink" style={{ left: x(bar) }} />
      <div data-part="band" className={`absolute top-1/2 h-2.5 -translate-y-1/2 rounded-[3px] ${t.band}`} style={{ left: x(low), width: x(high - low) }} />
      <div data-part="dot" className={`absolute top-1/2 h-5 w-1 -translate-x-1/2 -translate-y-1/2 rounded-full ${t.dot}`} style={{ left: x(score) }} />
    </div>
  );
}
