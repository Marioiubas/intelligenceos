"use client";
/**
 * An instrument for the rule behind every deployment: set how many samples a
 * model was measured on and how many it got right, and see whether that earns
 * a pass. The interval and verdict are computed with the engine's own rule
 * (lib/evidence.ts), against the bar and minimum of the recorded
 * order-extraction task. The first preset is that recorded run; the others
 * are examples and are labelled so.
 */
import { animate, stagger, utils } from "animejs";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { verdict, wilson } from "@/lib/evidence";
import { canMove } from "@/lib/motion";

const BAR = 0.8;
const MIN = 100;
const MAX = 400;
const COLS = 40;

const PRESETS = [
  { label: "The recorded run", n: 200, share: 98 },
  { label: "Too few samples", n: 60, share: 88.5 },
  { label: "Near the bar", n: 400, share: 82.5 },
  { label: "Not good enough", n: 300, share: 71 },
];

const TONE = {
  pass: { word: "Pass", text: "text-pass", dot: "bg-pass", band: "bg-pass/30" },
  inconclusive: { word: "Inconclusive", text: "text-inconclusive", dot: "bg-inconclusive", band: "bg-inconclusive/30" },
  fail: { word: "Fail", text: "text-fail", dot: "bg-fail", band: "bg-fail/30" },
} as const;

// A fixed shuffle, so which samples are wrong does not jump about as you drag.
const ORDER = (() => {
  const a = Array.from({ length: MAX }, (_, i) => i);
  let s = 7;
  for (let i = MAX - 1; i > 0; i--) {
    s = (s * 1103515245 + 12345) % 2147483648;
    const j = s % (i + 1);
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
})();

const at = (v: number) => ((Math.min(1, Math.max(0.5, v)) - 0.5) / 0.5) * 100;

export function EarnAPass() {
  const [n, setN] = useState(PRESETS[0].n);
  const [share, setShare] = useState(PRESETS[0].share);
  const k = Math.round((share / 100) * n);
  const p = k / n;
  const ci = wilson(k, n);
  const v = verdict(n, ci, BAR, MIN);
  const t = TONE[v];

  const wrong = useMemo(() => new Set(ORDER.filter((i) => i < n).slice(0, n - k)), [n, k]);
  const field = useRef<HTMLDivElement>(null);
  const word = useRef<HTMLSpanElement>(null);
  const chart = useRef<HTMLDivElement>(null);
  const shown = useRef({ p, low: ci.low, high: ci.high });
  const wave = useRef(false);

  // The chart follows the numbers with a little weight, rather than jumping.
  useLayoutEffect(() => {
    const el = chart.current;
    if (!el) return;
    const paint = () => {
      const s = shown.current;
      el.style.setProperty("--p", `${at(s.p)}%`);
      el.style.setProperty("--low", `${at(s.low)}%`);
      el.style.setProperty("--high", `${at(s.high)}%`);
    };
    if (!canMove()) {
      shown.current = { p, low: ci.low, high: ci.high };
      paint();
      return;
    }
    const a = animate(shown.current, { p, low: ci.low, high: ci.high, duration: 650, ease: "outExpo", onUpdate: paint });
    return () => {
      a.pause();
    };
  }, [p, ci.low, ci.high]);

  useEffect(() => {
    if (!word.current || !canMove()) return;
    const a = animate(word.current, { y: ["55%", "0%"], opacity: [0, 1], duration: 520, ease: "outExpo" });
    return () => {
      a.revert();
    };
  }, [v]);

  // Presets re-deal the samples in a wave; dragging just updates them.
  useEffect(() => {
    if (!wave.current || !field.current || !canMove()) return;
    wave.current = false;
    const cells = field.current.children;
    const a = animate(cells, { scale: [0.2, 1], duration: 620, delay: stagger(16, { grid: [COLS, MAX / COLS], from: "first" }), ease: "outBack(1.6)" });
    return () => {
      a.pause();
      utils.set(cells, { scale: 1 });
    };
  }, [n, share]);

  const why =
    v === "fail"
      ? `Even the upper end, ${ci.high.toFixed(3)}, is below the bar. It does not serve this task.`
      : v === "pass"
        ? `The lower end, ${ci.low.toFixed(3)}, clears the bar on ${n} samples. It may serve this task.`
        : n < MIN
          ? `${n} samples is under the minimum of ${MIN}. Measure more before you trust it.`
          : `The interval still crosses the bar. ${p >= BAR ? "The score looks good enough, but it is not proof." : "Measure more to settle it."}`;

  return (
    <div data-lab data-verdict={v} className="grid overflow-hidden rounded-panel border border-line-strong bg-surface lg:grid-cols-[minmax(0,1fr)_minmax(0,2.1fr)]">
      <div className="flex flex-col gap-8 border-b border-line p-6 sm:p-8 lg:border-r lg:border-b-0">
        <div role="group" aria-label="Examples" className="flex flex-wrap gap-2">
          {PRESETS.map((x) => {
            const on = x.n === n && x.share === share;
            return (
              <button
                key={x.label}
                type="button"
                aria-pressed={on}
                onClick={() => {
                  wave.current = true;
                  setN(x.n);
                  setShare(x.share);
                }}
                className="rounded-control border border-line-strong px-3 py-1.5 text-[14px] text-ink-2 transition-colors hover:border-ink hover:text-ink aria-pressed:border-ink aria-pressed:bg-ink aria-pressed:text-paper"
              >
                {x.label}
              </button>
            );
          })}
        </div>
        <Slider label="Samples measured" value={n} min={10} max={MAX} step={10} show={String(n)} onChange={setN} />
        <Slider label="Answered correctly" value={share} min={50} max={100} step={0.5} show={`${k} of ${n}`} onChange={setShare} />
        <p className="mt-auto text-[13px] leading-relaxed text-muted">
          The first example is the recorded order-extraction run. The rest are made up to show the rule. The bar is 0.80 on at least {MIN} samples, as in that run.
        </p>
      </div>

      <div className="flex flex-col p-6 sm:p-8">
        <div className="flex flex-wrap items-end justify-between gap-x-8 gap-y-3">
          <p className="overflow-hidden pb-1 text-[clamp(2.5rem,6vw,4.5rem)] leading-none font-medium tracking-[-0.05em]" aria-live="polite">
            <span ref={word} className={`inline-block ${t.text}`}>
              {t.word}
            </span>
          </p>
          <p className="font-mono text-[14px] text-ink-2 tabular-nums">
            {p.toFixed(3)} [{ci.low.toFixed(3)}, {ci.high.toFixed(3)}]
          </p>
        </div>

        <div ref={chart} className="relative mt-8 mb-8 h-16" role="img" aria-label={`Score ${p.toFixed(3)}, 95% interval ${ci.low.toFixed(3)} to ${ci.high.toFixed(3)}, bar 0.80, ${n} samples: ${t.word}`}>
          <div className="absolute inset-x-0 top-1/2 h-px bg-line-strong" />
          {[0.5, 0.6, 0.7, 0.8, 0.9, 1].map((x) => (
            <span key={x} className={`absolute top-full font-mono text-[12px] ${x === 0.5 ? "" : x === 1 ? "-translate-x-full" : "-translate-x-1/2"} ${x === BAR ? "text-ink" : "text-muted"}`} style={{ left: `${at(x)}%` }}>
              {x === BAR ? "bar 0.80" : x.toFixed(1)}
            </span>
          ))}
          <div className="absolute inset-y-0 border-l border-dashed border-ink" style={{ left: `${at(BAR)}%` }} />
          <div className={`absolute top-1/2 h-5 -translate-y-1/2 rounded-[4px] transition-colors ${t.band}`} style={{ left: "var(--low)", width: "calc(var(--high) - var(--low))" }} />
          <div className={`absolute top-1/2 h-9 w-1.5 -translate-x-1/2 -translate-y-1/2 rounded-full transition-colors ${t.dot}`} style={{ left: "var(--p)" }} />
        </div>

        <p className="min-h-[3em] text-[17px] leading-relaxed text-ink">{why}</p>

        <div ref={field} aria-hidden="true" className="mt-4 grid gap-[2px] text-ink sm:gap-[3px]" style={{ gridTemplateColumns: `repeat(${COLS}, minmax(0, 1fr))` }}>
          {Array.from({ length: MAX }, (_, i) => (
            <span key={i} className={`sample ${i >= n ? "sample-none" : wrong.has(i) ? "sample-wrong" : "sample-right"}`} />
          ))}
        </div>
        <p className="mt-4 flex flex-wrap gap-x-6 gap-y-1 text-[13px] text-muted">
          <span className="inline-flex items-center gap-2 text-muted">
            <span className="sample sample-right size-2.5 text-ink" /> Right
          </span>
          <span className="inline-flex items-center gap-2">
            <span className="sample sample-wrong size-2.5 text-ink" /> Wrong
          </span>
          <span className="inline-flex items-center gap-2">
            <span className="sample sample-none size-2.5 text-ink" /> Not measured
          </span>
        </p>
      </div>
    </div>
  );
}

export function Slider({ label, value, min, max, step, show, onChange }: { label: string; value: number; min: number; max: number; step: number; show: string; onChange: (v: number) => void }) {
  return (
    <label className="block">
      <span className="flex items-baseline justify-between gap-4">
        <span className="text-[15px] text-ink-2">{label}</span>
        <span className="font-mono text-[15px] text-ink tabular-nums">{show}</span>
      </span>
      <input
        type="range"
        className="slider mt-3"
        min={min}
        max={max}
        step={step}
        value={value}
        aria-valuetext={show}
        style={{ ["--fill" as string]: `${((value - min) / (max - min)) * 100}%` }}
        onChange={(e) => onChange(Number(e.target.value))}
      />
    </label>
  );
}
