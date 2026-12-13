"use client";
import { RotateCcw } from "lucide-react";
import { animate, createScope, createTimeline, onScroll, scrambleText, stagger } from "animejs";
import { useEffect, useRef, useState } from "react";
import { SITE } from "@/lib/site";

/*
 * Replays one routing decision from the recorded run in
 * examples/order-extraction (output unedited). Nothing here is simulated:
 * every string below appears in that transcript.
 */

const STEPS = ["Policy", "Evidence", "Served"] as const;

type Lane = {
  loc: "owned" | "confidential" | "external";
  where: string;
  model: string | null;
  verdict: "selected" | "refused" | "none";
  reason: string;
};

const LANES: Lane[] = [
  { loc: "owned", where: "Your hardware", model: "qwen-0.5b", verdict: "selected", reason: "evaluation #1 pass" },
  { loc: "confidential", where: "Confidential provider", model: null, verdict: "none", reason: "no provider in this workspace" },
  { loc: "external", where: "External API", model: "frontier-mini", verdict: "refused", reason: "data class restricted is not allowed at external locations; no evaluation of frontier-mini on task order-extraction" },
];

export function DecisionReplay() {
  const ref = useRef<HTMLDivElement>(null);
  const [reduce, setReduce] = useState(false);
  const [animated, setStage] = useState(-1);
  const [run, setRun] = useState(0);
  // With reduced motion the replay shows its end state and never animates.
  const stage = reduce ? STEPS.length - 1 : animated;

  useEffect(() => {
    const mq = matchMedia("(prefers-reduced-motion: reduce)");
    const sync = () => setReduce(mq.matches);
    sync();
    mq.addEventListener("change", sync);
    return () => mq.removeEventListener("change", sync);
  }, []);

  // The sequence is one anime.js timeline, started when the card is in view.
  useEffect(() => {
    const el = ref.current;
    if (!el || reduce) return;
    const tl = createTimeline({ autoplay: onScroll({ target: el, enter: "bottom-=120 top", repeat: false }) });
    tl.call(() => setStage(-1), 0);
    STEPS.forEach((_, i) => tl.call(() => setStage(i), 700 + i * 1500));
    return () => {
      tl.revert();
    };
  }, [reduce, run]);

  // Whatever the last stage rendered plays in with anime.js.
  useEffect(() => {
    const el = ref.current;
    if (!el || reduce) return;
    const scope = createScope({ root: el }).add(() => {
      el.querySelectorAll<HTMLElement>("[data-step-bar]").forEach((b, i) => animate(b, { scaleX: i <= stage ? 1 : 0, duration: 600, ease: "inOutQuart" }));
      const fresh = el.querySelectorAll<HTMLElement>("[data-enter]:not([data-entered])");
      fresh.forEach((f) => f.setAttribute("data-entered", ""));
      const fades = Array.from(fresh).filter((f) => f.dataset.enter === "fade");
      if (fades.length) animate(fades, { opacity: [0, 1], y: [4, 0], duration: 450, delay: stagger(60), ease: "outQuad" });
      fresh.forEach((f) => {
        if (f.dataset.enter === "scramble") animate(f, { innerHTML: scrambleText({ chars: "a-z0-9", duration: 650 }), duration: 650 });
      });
      el.querySelectorAll<HTMLElement>("[data-chosen]").forEach((c) =>
        animate(c, { scale: [0.98, 1], duration: 700, ease: "outElastic(1, .6)" }),
      );
    });
    return () => scope.revert();
  }, [stage, reduce]);

  const policyDone = stage >= 0;
  const evidenceDone = stage >= 1;
  const served = stage >= 2;

  return (
    <div ref={ref} className="rounded-panel border border-line-strong bg-surface">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-line px-5 py-3.5 font-mono text-[13px]">
        <span className="text-ink">POST /v1/chat/completions</span>
        <span className="text-muted">x-intelos-data-class: restricted</span>
        <span className="text-muted">{'"model": "orders"'}</span>
      </div>

      <ol className="flex gap-1 px-5 pt-4" aria-label="Decision steps">
        {STEPS.map((s, i) => (
          <li key={s} className="flex flex-1 flex-col gap-1.5">
            <span className="h-0.5 overflow-hidden rounded-full bg-line">
              <span data-step-bar className="block h-full origin-left bg-ink" style={{ transform: `scaleX(${stage >= i ? 1 : 0})` }} />
            </span>
            <span className={stage >= i ? "text-sm text-ink" : "text-sm text-faint"}>{s}</span>
          </li>
        ))}
      </ol>

      <ul className="space-y-2 px-5 py-4">
        {LANES.map((l) => {
          const closed = policyDone && l.verdict !== "selected";
          const chosen = served && l.verdict === "selected";
          return (
            <li
              key={l.loc}
              {...(chosen ? { "data-chosen": "" } : {})}
              className={`grid grid-cols-[28px_minmax(0,1fr)] gap-x-3 rounded-control border px-3 py-3 transition-[border-color,background-color,opacity] duration-500 ${chosen ? "border-ink bg-paper" : "border-line"} ${closed ? "opacity-60" : ""}`}
            >
              <span className={`loc-${l.loc} mt-0.5 size-[22px] rounded-[4px] text-ink`} aria-hidden />
              <div className="min-w-0">
                <div className="flex flex-wrap items-baseline gap-x-3">
                  <span className="font-medium text-ink">{l.where}</span>
                  {l.model && <span className="font-mono text-[13px] text-ink-2">{l.model}</span>}
                  {closed && l.verdict === "refused" && (
                    <span key={`r${run}`} data-enter="scramble" className="ml-auto text-sm font-medium text-fail">
                      Refused
                    </span>
                  )}
                  {chosen && (
                    <span key={`s${run}`} data-enter="scramble" className="ml-auto text-sm font-medium text-pass">
                      Selected
                    </span>
                  )}
                </div>
                {closed && (
                  <p key={`p${run}`} data-enter="fade" className={`mt-1 text-[13px] leading-snug ${l.verdict === "refused" ? "text-fail" : "text-muted"}`}>
                    {l.reason}
                  </p>
                )}
                {l.verdict === "selected" && evidenceDone && <Interval key={run} animate={!reduce} />}
              </div>
            </li>
          );
        })}
      </ul>

      <div className="min-h-[92px] border-t border-line px-5 py-4 font-mono text-[13px] leading-relaxed">
        {served ? (
          <div key={`out${run}`}>
            <div data-enter="fade" className="text-ink-2">HTTP/1.1 200 OK</div>
            <div data-enter="fade" className="text-muted">x-intelos-model: qwen-0.5b</div>
            <div data-enter="fade" className="text-muted">x-intelos-location: owned</div>
            <div data-enter="scramble" className="text-ink">{`{"sku": "RT-0981", "quantity": 250}`}</div>
          </div>
        ) : (
          <div key={policyDone ? `p${run}` : `w${run}`} data-enter="fade" className="text-faint">
            {policyDone ? "restricted → allowed locations: owned" : "Waiting for a decision"}
          </div>
        )}
      </div>

      <div className="flex items-start gap-3 border-t border-line px-5 py-3 text-[13px] text-muted">
        <p className="flex-1">
          Replayed from a recorded run on {SITE.recordedRunDate}. The orders are synthetic; the model is Qwen2.5-0.5B on a 4-vCPU machine with no GPU. Output unedited.
        </p>
        <button onClick={() => setRun((r) => r + 1)} className="inline-flex items-center gap-1.5 rounded-control px-2 py-1 text-ink-2 hover:bg-sunken" aria-label="Replay the decision">
          <RotateCcw size={13} /> Replay
        </button>
      </div>
    </div>
  );
}

/** Score 0.980 with its 95% interval [0.950, 0.992] against the 0.80 bar, n = 200. */
function Interval({ animate: play }: { animate: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  const x = (v: number) => `${((v - 0.5) / 0.5) * 100}%`;
  useEffect(() => {
    const el = ref.current;
    if (!el || !play) return;
    const w = el.getBoundingClientRect().width;
    const tl = createTimeline({ defaults: { ease: "outExpo" } })
      .add(el.querySelector("[data-part=dot]")!, { x: [-w * 0.96, 0], opacity: [0, 1], duration: 900 })
      .add(el.querySelector("[data-part=band]")!, { scaleX: [0, 1], opacity: [0, 1], duration: 600 }, "-=500");
    return () => {
      tl.revert();
    };
  }, [play]);
  return (
    <div className="mt-2.5">
      <div ref={ref} className="relative h-5" role="img" aria-label="Score 0.980, 95% interval 0.950 to 0.992, threshold 0.80, 200 samples: pass">
        <div className="absolute inset-x-0 top-1/2 h-px bg-line-strong" />
        <div className="absolute top-0 bottom-0 border-l border-dashed border-ink-2" style={{ left: x(0.8) }} />
        <div data-part="band" className="absolute top-1/2 h-1.5 -translate-y-1/2 rounded-full bg-pass/35" style={{ left: x(0.95), width: `${((0.992 - 0.95) / 0.5) * 100}%` }} />
        <div data-part="dot" className="absolute top-1/2 size-2.5 -translate-x-1/2 -translate-y-1/2 rounded-full bg-pass" style={{ left: x(0.98) }} />
      </div>
      <div className="mt-1 flex flex-wrap justify-between gap-x-4 font-mono text-[12px] text-muted">
        <span>json_fields 0.980 [0.950, 0.992]</span>
        <span>bar 0.80, n = 200</span>
      </div>
    </div>
  );
}
