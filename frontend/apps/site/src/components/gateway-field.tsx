"use client";
/**
 * The hero picture: an illustration of the gateway's rule, drawn and run
 * with anime.js. Requests flow in from your applications and stop at the
 * gateway for a decision. Restricted requests (filled dots) only ever leave
 * towards your own hardware; other requests (rings) may go to any location
 * with a passing evaluation; a request no model has earned is refused at
 * the gateway and goes nowhere.
 *
 * It is a picture of the rule, not live traffic: the caption says so, and
 * nothing in it is a count or a measurement.
 *
 * The lines draw in on load, then requests flow while the picture is on
 * screen and the tab is visible. With reduced motion the schematic is shown
 * still and nothing moves.
 */
import { animate, createDrawable, createMotionPath, createTimeline, stagger, utils } from "animejs";
import { useEffect, useRef } from "react";

const W = 1200;
const H = 360;
const GATE = { x: 560, y: 180, half: 64 };
const DEST_X = 930;
const SOURCES = [52, 104, 156, 204, 256, 308];

const DESTS = [
  { id: "owned", y: 78, short: "Owned", label: "Your hardware", note: "Restricted data may go here" },
  { id: "confidential", y: 180, short: "Confidential", label: "Confidential provider", note: "Only with a passing evaluation" },
  { id: "external", y: 282, short: "External", label: "External API", note: "Never for restricted data" },
] as const;
type Dest = (typeof DESTS)[number]["id"];

const inPath = (y: number) => `M0 ${y} C 250 ${y}, 330 ${GATE.y}, ${GATE.x - 8} ${GATE.y}`;
const outPath = (y: number) =>
  y === GATE.y
    ? `M${GATE.x + 8} ${GATE.y} L ${DEST_X} ${GATE.y}`
    : `M${GATE.x + 8} ${GATE.y} C 700 ${GATE.y}, 700 ${y}, 800 ${y} L ${DEST_X} ${y}`;

const POOL = 10;
const TRAIL = 3;

export function GatewayField() {
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const root = ref.current;
    if (!root) return;
    const html = document.documentElement;
    if (!html.classList.contains("motion-ok") || matchMedia("(prefers-reduced-motion: reduce)").matches) {
      root.dataset.still = "";
      return;
    }

    const $ = <T extends Element>(s: string) => Array.from(root.querySelectorAll<T>(s));
    const lines = $<SVGPathElement>("[data-line]");
    const gate = root.querySelector<SVGRectElement>("[data-gate]")!;
    const refusal = root.querySelector<HTMLElement>("[data-refusal]")!;
    const ins = $<SVGPathElement>("[data-in]");
    const outs = Object.fromEntries($<SVGPathElement>("[data-out]").map((p) => [p.dataset.out, p])) as Record<Dest, SVGPathElement>;
    const marks = Object.fromEntries($<HTMLElement>("[data-mark]").map((m) => [m.dataset.mark, m])) as Record<Dest, HTMLElement>;
    const rings = Object.fromEntries($<SVGCircleElement>("[data-ring]").map((r) => [r.dataset.ring, r])) as Record<Dest, SVGCircleElement>;
    const pulses = $<SVGGElement>("[data-pulse]");
    const free = [...pulses];
    const live = new Set<{ revert(): unknown; pause(): unknown }>();

    // 1. The schematic draws itself in: inputs, the gateway, then the three lanes.
    root.dataset.drawn = "";
    const intro = createTimeline({ defaults: { ease: "inOutQuart" } })
      .add(createDrawable(lines.filter((l) => l.dataset.line === "in")), { draw: ["0 0", "0 1"], duration: 1100, delay: stagger(70) }, 200)
      .add(gate, { scaleY: [0, 1], opacity: [0, 1], duration: 700, ease: "outExpo" }, "-=500")
      .add(createDrawable(lines.filter((l) => l.dataset.line === "out" && !l.hasAttribute("data-dashed"))), { draw: ["0 0", "0 1"], duration: 900, delay: stagger(110) }, "-=450")
      // Dashed lines fade in: drawing them would replace the dash pattern.
      .add(lines.filter((l) => l.hasAttribute("data-dashed")), { opacity: [0, 1], duration: 700, ease: "outQuad" }, "-=600")
      .add($("[data-dest]"), { opacity: [0, 1], x: [-8, 0], duration: 700, delay: stagger(110), ease: "outQuart" }, "-=700")
      .add(root.parentElement!.querySelectorAll("[data-legend]"), { opacity: [0, 1], duration: 600, ease: "outQuad" }, "-=300");

    // 2. Requests flow. Each one is a dot and a short fading trail.
    const pick = (): { restricted: boolean; to: Dest | null } => {
      const r = Math.random();
      if (r < 0.12) return { restricted: Math.random() < 0.5, to: null }; // no model has earned it: refused
      const restricted = Math.random() < 0.45;
      if (restricted) return { restricted, to: "owned" };
      const d = Math.random();
      return { restricted, to: d < 0.55 ? "owned" : d < 0.8 ? "confidential" : "external" };
    };

    const arrive = (to: Dest) => {
      animate(marks[to], { scale: [1, 1.28, 1], duration: 650, ease: "outElastic(1, .55)" });
      animate(rings[to], { r: [6, 26], opacity: [0.55, 0], duration: 900, ease: "outQuart" });
    };

    const refuse = () => {
      animate(gate, { fill: ["var(--fail)", "var(--ink)"], duration: 900, ease: "outQuad" });
      animate(refusal, { opacity: [0, 1, 1, 0], y: [4, 0, 0, -4], duration: 1500, ease: "outQuad" });
    };

    const send = () => {
      const g = free.pop();
      if (!g) return;
      const { restricted, to } = pick();
      const dots = Array.from(g.children) as SVGCircleElement[];
      g.dataset.kind = restricted ? "restricted" : "other";
      dots.forEach((d, i) => utils.set(d, { opacity: [1, 0.38, 0.16][i] }));
      const source = ins[Math.floor(Math.random() * ins.length)];
      const trail = { delay: stagger(42) };

      const tl = createTimeline({
        onComplete: () => {
          live.delete(tl);
          utils.set(dots, { opacity: 0 });
          free.push(g);
        },
      });
      tl.add(dots, { ...createMotionPath(source), ...trail, duration: 1500, ease: "inOutSine" });
      // A brief stop at the gateway: this is where the decision is made.
      tl.call(() => animate(gate, { scaleX: [1, 1.6, 1], duration: 380, ease: "outQuad" }), "+=40");
      if (to) {
        tl.add(dots, { ...createMotionPath(outs[to]), delay: stagger(42), duration: 1400, ease: "inOutSine" }, "+=160");
        tl.call(() => arrive(to), "-=60");
        tl.add(dots, { opacity: 0, duration: 260, ease: "outQuad" });
      } else {
        tl.call(refuse, "+=60");
        tl.add(dots, { x: "-=14", opacity: 0, duration: 520, ease: "outQuad" }, "+=40");
      }
      live.add(tl);
    };

    // Flow only while the picture is on screen and the tab is visible.
    let timer: ReturnType<typeof setInterval> | null = null;
    let onScreen = false;
    const sync = () => {
      const run = onScreen && !document.hidden;
      if (run && !timer) {
        send();
        timer = setInterval(send, 620);
      } else if (!run && timer) {
        clearInterval(timer);
        timer = null;
      }
    };
    const start = setTimeout(() => {
      seen.observe(root);
    }, 1900);
    const seen = new IntersectionObserver(([e]) => {
      onScreen = e.isIntersecting;
      sync();
    });
    document.addEventListener("visibilitychange", sync);

    return () => {
      clearTimeout(start);
      seen.disconnect();
      document.removeEventListener("visibilitychange", sync);
      if (timer) clearInterval(timer);
      live.forEach((t) => t.revert());
      intro.revert();
      delete root.dataset.drawn;
    };
  }, []);

  const pct = (v: number, of: number) => `${(v / of) * 100}%`;

  return (
    <figure className="m-0">
      <div ref={ref} data-gateway className="relative" style={{ aspectRatio: `${W} / ${H}` }}>
        <svg viewBox={`0 0 ${W} ${H}`} className="absolute inset-0 size-full overflow-visible" aria-hidden="true">
          {SOURCES.map((y) => (
            <path key={`i${y}`} data-line="in" data-in d={inPath(y)} fill="none" stroke="var(--line-strong)" strokeWidth={1} vectorEffect="non-scaling-stroke" />
          ))}
          {DESTS.map((d) => (
            <path
              key={`o${d.id}`}
              data-line="out"
              data-out={d.id}
              d={outPath(d.y)}
              fill="none"
              stroke={d.id === "owned" ? "var(--ink-2)" : "var(--line-strong)"}
              strokeWidth={d.id === "owned" ? 1.5 : 1}
              strokeDasharray={d.id === "external" ? "5 6" : undefined}
              data-dashed={d.id === "external" ? "" : undefined}
              vectorEffect="non-scaling-stroke"
            />
          ))}
          {DESTS.map((d) => (
            <circle key={`r${d.id}`} data-ring={d.id} cx={DEST_X} cy={d.y} r={6} fill="none" stroke="var(--ink)" strokeWidth={1} opacity={0} />
          ))}
          <rect
            data-gate
            x={GATE.x - 4}
            y={GATE.y - GATE.half}
            width={8}
            height={GATE.half * 2}
            rx={4}
            fill="var(--ink)"
            style={{ transformBox: "fill-box", transformOrigin: "center" }}
          />
          {Array.from({ length: POOL }, (_, p) => (
            <g key={p} data-pulse className="text-ink">
              {Array.from({ length: TRAIL }, (_, t) => (
                <circle key={t} r={t === 0 ? 4.5 : 3.5 - t * 0.6} opacity={0} />
              ))}
            </g>
          ))}
        </svg>

        <p className="absolute top-0 left-0 -translate-y-full pb-2 text-[12px] text-muted sm:text-[13px]">Requests from your applications</p>

        <div className="absolute -translate-x-1/2 text-center" style={{ left: pct(GATE.x, W), top: pct(GATE.y + GATE.half + 14, H) }}>
          <p className="text-[12px] font-medium whitespace-nowrap text-ink sm:text-[13px]">Gateway</p>
          <p className="hidden text-[12px] whitespace-nowrap text-muted sm:block">checks policy, then evidence</p>
        </div>
        <p
          data-refusal
          className="absolute -translate-x-1/2 text-[12px] font-medium whitespace-nowrap text-fail opacity-0 sm:text-[13px]"
          style={{ left: pct(GATE.x, W), top: pct(GATE.y - GATE.half - 30, H) }}
          aria-hidden="true"
        >
          Refused: no model has earned it
        </p>

        {DESTS.map((d) => (
          <div key={d.id} data-dest className="absolute flex -translate-y-1/2 items-start gap-2.5 sm:gap-3" style={{ left: `calc(${pct(DEST_X, W)} - 9px)`, top: pct(d.y, H) }}>
            <span data-mark={d.id} className={`loc-${d.id} mt-0.5 block size-[14px] shrink-0 rounded-[3px] text-ink sm:size-[18px]`} />
            <span className="min-w-0">
              <span className="block text-[12px] leading-tight font-medium whitespace-nowrap text-ink sm:hidden">{d.short}</span>
              <span className="hidden text-[15px] leading-tight font-medium text-ink sm:block">{d.label}</span>
              <span className="hidden text-[13px] leading-snug text-muted md:block">{d.note}</span>
            </span>
          </div>
        ))}
      </div>

      <figcaption data-legend className="mt-6 flex flex-wrap items-center gap-x-6 gap-y-2 text-[13px] text-muted">
        <span className="inline-flex items-center gap-2">
          <span className="size-2.5 rounded-full bg-ink" /> Restricted data
        </span>
        <span className="inline-flex items-center gap-2">
          <span className="size-2.5 rounded-full border-[1.5px] border-ink" /> Other data
        </span>
        <span className="sm:ml-auto">An illustration of the routing rule, not live traffic.</span>
      </figcaption>
    </figure>
  );
}
