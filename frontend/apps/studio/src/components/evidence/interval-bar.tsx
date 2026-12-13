"use client";
import { createTimeline } from "animejs";
import { useEffect, useRef } from "react";
import { cn } from "@/lib/cn";
import type { Verdict } from "@/lib/services/schemas";

/**
 * Score, confidence interval and threshold on one 0–1 scale. This is the
 * evidence behind a pass or fail, so it gets drawn rather than summarised.
 * On mount anime.js draws it: the threshold drops in, the score travels from
 * 0 to its value while the reading counts up, then the interval opens.
 */
export function IntervalBar({ score, low, high, threshold, verdict, className }: { score: number; low: number; high: number; threshold: number; verdict: Verdict; className?: string }) {
  const p = (v: number) => `${Math.max(0, Math.min(1, v)) * 100}%`;
  const tone = { pass: "bg-pass", fail: "bg-fail", inconclusive: "bg-inconclusive", info: "bg-info" }[verdict];
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const el = ref.current;
    if (!el || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const width = el.querySelector<HTMLElement>("[data-part=track]")!.getBoundingClientRect().width;
    const reading = el.querySelector<HTMLElement>("[data-part=reading]")!;
    const n = { v: 0 };
    const tl = createTimeline({ defaults: { ease: "outExpo" } })
      .add(el.querySelector<HTMLElement>("[data-part=bar]")!, { scaleY: [0, 1], duration: 400, ease: "outBack" })
      .add(el.querySelector<HTMLElement>("[data-part=dot]")!, { x: [-width * Math.max(0, Math.min(1, score)), 0], opacity: [0, 1], duration: 1000 }, "-=200")
      .add(n, { v: score, duration: 1000, onUpdate: () => (reading.textContent = n.v.toFixed(3)) }, "<<")
      .add(el.querySelector<HTMLElement>("[data-part=band]")!, { scaleX: [0, 1], duration: 700 }, "-=600");
    return () => {
      tl.revert();
      reading.textContent = score.toFixed(3);
    };
  }, [score]);

  return (
    <div ref={ref} className={cn("w-full", className)}>
      <div data-part="track" className="relative h-6" role="img" aria-label={`Score ${score.toFixed(3)}, 95% interval ${low.toFixed(3)} to ${high.toFixed(3)}, threshold ${threshold}`}>
        <div className="absolute inset-x-0 top-1/2 h-px -translate-y-1/2 bg-line" />
        {[0, 0.25, 0.5, 0.75, 1].map((t) => (
          <div key={t} className="absolute top-1/2 h-1.5 w-px -translate-y-1/2 bg-line-strong" style={{ left: p(t) }} />
        ))}
        <div data-part="band" className={cn("absolute top-1/2 h-2 origin-center -translate-y-1/2 rounded-full opacity-30", tone)} style={{ left: p(low), width: `calc(${p(high)} - ${p(low)})` }} />
        <div data-part="dot" className={cn("absolute top-1/2 size-3 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-surface", tone)} style={{ left: p(score) }} />
        <div data-part="bar" className="absolute inset-y-0 w-0 border-l border-dashed border-ink" style={{ left: p(threshold) }} />
      </div>
      <div className="relative h-4 text-2xs text-muted tabular-nums">
        <span className="absolute left-0">0</span>
        <span className="absolute -translate-x-1/2 text-ink" style={{ left: p(threshold) }}>
          ≥ {threshold}
        </span>
        <span className="absolute right-0">1</span>
      </div>
      <div className="text-xs text-ink-2 tabular-nums">
        <span data-part="reading">{score.toFixed(3)}</span> <span className="text-muted">[{low.toFixed(3)}, {high.toFixed(3)}]</span>
      </div>
    </div>
  );
}
