"use client";
import { animate, createTimeline, stagger } from "animejs";
import { useLayoutEffect, useRef } from "react";
import { cn } from "@/lib/cn";
import { motionOK } from "@/lib/motion";
import { countedStatus, type PostureEntry, type Verdict } from "@/lib/services/schemas";

const ORDER: Verdict[] = ["fail", "inconclusive", "pass", "info"];
const STROKE: Record<Verdict, string> = { fail: "stroke-fail", inconclusive: "stroke-inconclusive", pass: "stroke-pass", info: "stroke-line-strong" };
const SIZE = 132;
const R = 54;
const C = 2 * Math.PI * R;
const GRID = 11;

/**
 * The workspace posture as a ring: one segment per subject with evidence,
 * failing first, coloured by the status it counts as (`counted_status`). On first view anime.js
 * ripples the dot field out from the centre, draws the segments in order,
 * sweeps once round the ring and pulses whatever is failing.
 */
export function PostureDial({ entries, className }: { entries: PostureEntry[]; className?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const sorted = [...entries].sort((a, b) => ORDER.indexOf(countedStatus(a)) - ORDER.indexOf(countedStatus(b)));
  const n = sorted.length;
  const gap = n > 1 ? 3 : 0;
  const seg = n ? C / n : C;
  const len = Math.max(seg - gap, 0.5);
  const passing = entries.filter((e) => countedStatus(e) === "pass").length;

  // Layout effect: segments are reset before the browser paints them.
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el || !motionOK() || !n) return;
    const segs = el.querySelectorAll<SVGCircleElement>("[data-seg]");
    const dots = el.querySelectorAll<HTMLElement>("[data-dot]");
    const sweep = el.querySelector<SVGCircleElement>("[data-sweep]")!;
    const count = el.querySelector<HTMLElement>("[data-count]")!.firstChild as Text;
    const failing = el.querySelectorAll<SVGCircleElement>("[data-seg='fail']");
    segs.forEach((s) => s.setAttribute("stroke-dasharray", `0 ${C}`));
    const o = { v: 0 };
    count.data = "0";
    const tl = createTimeline({ defaults: { ease: "outExpo" } })
      .add(dots, { opacity: [0, 0.9, 0.35], scale: [0, 1], duration: 900, delay: stagger(28, { grid: [GRID, GRID], from: "center" }) }, 0)
      .add(segs, { strokeDasharray: [`0 ${C}`, `${len} ${C - len}`], duration: 700, delay: stagger(Math.min(90, 900 / n)) }, 150)
      .add(o, { v: passing, duration: 900, onUpdate: () => (count.data = String(Math.round(o.v))) }, 250)
      .add(sweep, { rotate: [0, 360], opacity: [0, 0.55, 0], duration: 1100, ease: "inOutSine" }, "-=300");
    if (failing.length) tl.add(failing, { strokeWidth: [10, 15, 10], duration: 700, ease: "inOutQuad", delay: stagger(80) }, "-=500");
    return () => {
      tl.revert();
      segs.forEach((s) => s.setAttribute("stroke-dasharray", `${len} ${C - len}`));
      count.data = String(passing);
    };
  }, [n, len, passing]);

  const counts = ORDER.map((v) => [v, entries.filter((e) => countedStatus(e) === v).length] as const).filter(([, c]) => c);
  return (
    <div
      ref={ref}
      role="img"
      aria-label={`${passing} of ${n} subjects passing: ${counts.map(([v, c]) => `${c} ${v}`).join(", ")}`}
      className={cn("relative grid shrink-0 place-items-center", className)}
      style={{ width: SIZE, height: SIZE }}
    >
      <div className="absolute inset-0 grid" style={{ gridTemplateColumns: `repeat(${GRID}, 1fr)` }} aria-hidden>
        {Array.from({ length: GRID * GRID }, (_, i) => (
          <span key={i} data-dot className="m-auto size-[3px] rounded-full bg-line-strong opacity-35" />
        ))}
      </div>
      <svg width={SIZE} height={SIZE} viewBox={`0 0 ${SIZE} ${SIZE}`} className="absolute inset-0 -rotate-90" aria-hidden>
        <circle cx={SIZE / 2} cy={SIZE / 2} r={R} fill="var(--surface)" className="stroke-sunken" strokeWidth={10} />
        {sorted.map((e, i) => (
          <circle
            key={e.seq}
            data-seg={countedStatus(e)}
            cx={SIZE / 2}
            cy={SIZE / 2}
            r={R}
            fill="none"
            className={STROKE[countedStatus(e)]}
            strokeWidth={10}
            strokeDasharray={`${len} ${C - len}`}
            strokeDashoffset={-i * seg}
          />
        ))}
        <circle data-sweep cx={SIZE / 2} cy={SIZE / 2} r={R} fill="none" className="stroke-ink" strokeWidth={10} strokeDasharray={`10 ${C - 10}`} opacity={0} style={{ transformOrigin: "50% 50%" }} />
      </svg>
      <div className="relative text-center leading-none">
        <div className="text-2xl font-semibold tracking-tight text-ink tabular-nums">
          <span data-count>{passing}</span>
          <span className="text-base text-faint">/{n}</span>
        </div>
        <div className="mt-1 text-2xs text-muted">passing</div>
      </div>
    </div>
  );
}

/** Pulses a verdict glyph once when the posture lands, to draw the eye to it. */
export function useLandingPulse(ref: React.RefObject<HTMLElement | null>, delay = 900) {
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el || !motionOK()) return;
    const a = animate(el, { scale: [0.6, 1.12, 1], opacity: [0, 1], duration: 900, delay, ease: "outElastic(1, .6)" });
    return () => {
      a.revert();
    };
  }, [ref, delay]);
}
