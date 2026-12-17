"use client";
/**
 * The engines, one control plane: each engine's line draws down into Studio
 * when the diagram scrolls into view, then work flows along the lines of the
 * open-source engines while it stays on screen. Trust (AegisQ) has a dashed
 * line that carries nothing: it stays private and out of the flow until it
 * has been independently reviewed.
 */
import { BRAND, ENGINES } from "@intelos/brand";
import { animate, createDrawable, createMotionPath, createTimeline, onScroll, stagger, utils } from "animejs";
import { useEffect, useRef } from "react";

const W = 1200;
const H = 230;
const HUB = { x: 600, y: 196 };
// Evenly spaced across the width, whatever the number of engines.
const xs = ENGINES.map((_, k) => Math.round(((k + 0.5) * W) / ENGINES.length));
const TOP = 46;
const path = (x: number) => `M${x} ${TOP} C ${x} 130, ${HUB.x + (x - HUB.x) * 0.22} 120, ${HUB.x + (x - HUB.x) * 0.22} ${HUB.y - 18}`;

export function EngineHub() {
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const root = ref.current;
    if (!root) return;
    if (!document.documentElement.classList.contains("motion-ok") || matchMedia("(prefers-reduced-motion: reduce)").matches) {
      root.dataset.still = "";
      return;
    }
    const lines = Array.from(root.querySelectorAll<SVGPathElement>("[data-spoke]"));
    const open = lines.filter((l) => l.dataset.spoke === "open");
    const hub = root.querySelector<HTMLElement>("[data-hub]")!;
    const nodes = root.querySelectorAll<HTMLElement>("[data-node]");
    const dots = Array.from(root.querySelectorAll<SVGCircleElement>("[data-dot]"));
    let timer: ReturnType<typeof setInterval> | null = null;
    let i = 0;

    const flow = () => {
      const dot = dots[i % dots.length];
      const line = open[i % open.length];
      i += 1;
      utils.set(dot, { opacity: 1 });
      animate(dot, {
        ...createMotionPath(line),
        duration: 1500,
        ease: "inOutSine",
        onComplete: () => {
          utils.set(dot, { opacity: 0 });
          animate(hub, { boxShadow: ["0 0 0 0px var(--line-strong)", "0 0 0 6px transparent"], duration: 700, ease: "outQuad" });
        },
      });
    };

    const tl = createTimeline({
      autoplay: onScroll({ target: root, enter: "bottom-=80 top", repeat: false }),
      onBegin: () => (root.dataset.drawn = ""),
    })
      .add(nodes, { opacity: [0, 1], y: [-10, 0], duration: 700, delay: stagger(90), ease: "outQuart" })
      .add(createDrawable(open), { draw: ["0 0", "0 1"], duration: 1000, delay: stagger(120), ease: "inOutQuart" }, "-=400")
      .add(lines.filter((l) => l.dataset.spoke === "private"), { opacity: [0, 1], duration: 700, ease: "outQuad" }, "-=500")
      .add(hub, { opacity: [0, 1], scale: [0.92, 1], duration: 800, ease: "outElastic(1, .7)" }, "-=500")
      .call(() => {
        flow();
        timer = setInterval(() => !document.hidden && flow(), 700);
      });

    // Stop the flow when the diagram leaves the screen; resume when it returns.
    const seen = new IntersectionObserver(([e]) => {
      if (!e.isIntersecting && timer) {
        clearInterval(timer);
        timer = null;
      } else if (e.isIntersecting && !timer && tl.completed) {
        timer = setInterval(() => !document.hidden && flow(), 700);
      }
    });
    seen.observe(root);

    return () => {
      seen.disconnect();
      if (timer) clearInterval(timer);
      tl.revert();
      delete root.dataset.drawn;
    };
  }, []);

  const pct = (v: number, of: number) => `${(v / of) * 100}%`;

  return (
    <div ref={ref} data-hub-diagram className="relative mx-auto max-w-[1000px]" style={{ aspectRatio: `${W} / ${H}` }} role="img" aria-label={`${ENGINES.filter((e) => e.repo).map((e) => e.capability).join(", ")} feed ${BRAND.studio}; Trust stays private until reviewed`}>
      <svg viewBox={`0 0 ${W} ${H}`} className="absolute inset-0 size-full overflow-visible" aria-hidden="true">
        {ENGINES.map((e, k) => (
          <path
            key={e.id}
            data-spoke={e.repo ? "open" : "private"}
            d={path(xs[k])}
            fill="none"
            stroke={e.repo ? "var(--ink-2)" : "var(--line-strong)"}
            strokeWidth={e.repo ? 1.5 : 1}
            strokeDasharray={e.repo ? undefined : "4 6"}
            vectorEffect="non-scaling-stroke"
          />
        ))}
        {Array.from({ length: 6 }, (_, k) => (
          <circle key={k} data-dot r={4} fill="var(--ink)" opacity={0} />
        ))}
      </svg>

      {ENGINES.map((e, k) => (
        <div key={e.id} data-node className="absolute -translate-x-1/2 text-center" style={{ left: pct(xs[k], W), top: 0 }}>
          <span className={`block text-[11px] font-semibold whitespace-nowrap sm:text-[15px] ${e.repo ? "text-ink" : "text-faint"}`}>{e.capability}</span>
          <span className="hidden text-[12px] whitespace-nowrap text-faint sm:block">{e.name} · {e.repo ? "open source" : "private, under review"}</span>
        </div>
      ))}

      <div
        data-hub
        className="absolute -translate-x-1/2 -translate-y-1/2 rounded-full border border-ink bg-paper px-3 py-1.5 text-center text-[11px] font-medium whitespace-nowrap text-ink sm:px-5 sm:py-2.5 sm:text-[15px]"
        style={{ left: pct(HUB.x, W), top: pct(HUB.y, H) }}
      >
        {BRAND.studio}
      </div>
    </div>
  );
}
