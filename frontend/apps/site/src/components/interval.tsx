const TONE = {
  pass: { dot: "bg-pass", band: "bg-pass/30", text: "text-pass" },
  inconclusive: { dot: "bg-inconclusive", band: "bg-inconclusive/30", text: "text-inconclusive" },
  fail: { dot: "bg-fail", band: "bg-fail/30", text: "text-fail" },
} as const;

const BAR = 0.8;

/** A score with its 95% interval against a 0.80 bar, on a 0.5 to 1.0 axis. */
export function Interval({ verdict, score, low, high, n, label, text }: { verdict: keyof typeof TONE; score: number; low: number; high: number; n: number; label: string; text: string }) {
  const x = (v: number) => `${((v - 0.5) / 0.5) * 100}%`;
  const t = TONE[verdict];
  return (
    <div>
      <div className="flex items-baseline gap-3">
        <span className={`font-semibold ${t.text}`}>{label}</span>
        <span className="font-mono text-[13px] text-muted">
          {score.toFixed(2)} [{low.toFixed(2)}, {high.toFixed(2)}], n = {n}
        </span>
      </div>
      <div data-anim="interval" data-score={score} className="relative mt-3 h-6" role="img" aria-label={`${label}: score ${score}, interval ${low} to ${high}, bar ${BAR}, ${n} samples`}>
        <div data-part="axis" className="absolute inset-x-0 top-1/2 h-px bg-line-strong" />
        <div data-part="bar" className="absolute top-0 bottom-0 border-l border-dashed border-ink" style={{ left: x(BAR) }} />
        <div data-part="band" className={`absolute top-1/2 h-2 -translate-y-1/2 rounded-full ${t.band}`} style={{ left: x(low), width: `${((high - low) / 0.5) * 100}%` }} />
        <div data-part="dot" className={`absolute top-1/2 size-3 -translate-x-1/2 -translate-y-1/2 rounded-full ${t.dot}`} style={{ left: x(score) }} />
      </div>
      <p className="mt-2 text-[15px] text-muted">{text}</p>
    </div>
  );
}
