"use client";
/**
 * What each engine does, in the mark's own vocabulary of small cells:
 *
 *   computemesh    jobs land on three separate machines, one job per cell
 *   neuralsurgeon  an uneven run is adjusted column by column until level
 *   codeproof      a check sweeps across; one cell does not pass
 *   sandbox        an agent moves about inside a wall and never leaves it
 *   aegisq         outlines only and still: private until reviewed
 *
 * Plays while on screen. Without motion each glyph rests in a finished state.
 */
import type { EngineId } from "@intelos/brand";
import { createTimeline, stagger, type Timeline } from "animejs";
import { useEffect, useRef } from "react";
import { canMove } from "@/lib/motion";

const COLS = 11;
const ROWS = 5;
const PITCH = 16;
const SIZE = 12;
const CELLS = Array.from({ length: COLS * ROWS }, (_, i) => ({ i, x: i % COLS, y: Math.floor(i / COLS) }));

const LEVEL = [1, 4, 2, 5, 3, 1, 4, 2, 5, 2, 4];
const WRONG = 3 * COLS + 7;

type Look = "solid" | "outline" | "faint" | "none";
function look(id: EngineId, { i, x, y }: (typeof CELLS)[number]): Look {
  switch (id) {
    case "computemesh":
      return x === 3 || x === 7 ? "none" : y < 1 || y > 3 ? "none" : "solid";
    case "neuralsurgeon":
      return y >= ROWS - 3 ? "solid" : "faint";
    case "codeproof":
      return i === WRONG ? "outline" : "solid";
    case "sandbox":
      return x === 0 || y === 0 || x === COLS - 1 || y === ROWS - 1 ? "solid" : "none";
    case "aegisq":
      return "outline";
  }
}

export function EngineGlyph({ id }: { id: EngineId }) {
  const ref = useRef<SVGSVGElement>(null);

  useEffect(() => {
    const svg = ref.current;
    if (!svg || id === "aegisq" || !canMove()) return;
    const all = Array.from(svg.querySelectorAll<SVGRectElement>("[data-c]"));
    const pos = (el: Element) => Number((el as SVGElement).dataset.c);
    let tl: Timeline;

    // translateX/Y, not x/y: on a <rect> anime.js would animate the attributes.
    if (id === "computemesh") {
      // Jobs arrive one at a time, always on the machine with room.
      const machine = (e: Element) => Math.floor((pos(e) % COLS) / 4);
      const slot = (e: Element) => (Math.floor(pos(e) / COLS) - 1) * 3 + ((pos(e) % COLS) % 4);
      const order = [...all].sort((a, b) => slot(a) - slot(b) || machine(a) - machine(b));
      tl = createTimeline({ loop: true, loopDelay: 900, autoplay: false })
        .set(order, { opacity: 0.12 })
        .add(order, { opacity: [0.12, 1], translateY: [-10, 0], duration: 420, delay: stagger(85), ease: "outBack(2)" })
        .add(order, { opacity: 0.12, duration: 360, delay: stagger(60), ease: "inQuad" }, "+=700");
    } else if (id === "neuralsurgeon") {
      const height = (e: Element) => ROWS - Math.floor(pos(e) / COLS);
      const lit = (e: Element, level: number) => (height(e) <= level ? 1 : 0.12);
      tl = createTimeline({ loop: true, loopDelay: 1400, autoplay: false })
        .add(all, { opacity: (e: unknown) => lit(e as Element, LEVEL[pos(e as Element) % COLS]), duration: 500, ease: "outQuad" })
        .add(all, { opacity: (e: unknown) => lit(e as Element, 3), duration: 420, delay: (e: unknown) => (pos(e as Element) % COLS) * 130, ease: "outQuad" }, "+=500");
    } else if (id === "codeproof") {
      const by = (step: number) => (e: unknown) => (pos(e as Element) % COLS) * step;
      tl = createTimeline({ loop: true, loopDelay: 1500, autoplay: false })
        .set(all, { opacity: 0.12 })
        .add(all, { opacity: 1, duration: 260, delay: by(95), ease: "outQuad" })
        .add(all, { scale: [1, 1.22, 1], duration: 380, delay: by(95), ease: "outQuad" }, 0);
    } else {
      const agent = svg.querySelector("[data-agent]")!;
      const wall = (x: number, y: number) => all.filter((e) => pos(e) === y * COLS + x);
      const step = (x: number, y: number) => ({ translateX: x * PITCH, translateY: y * PITCH });
      const hit = { scale: [1, 1.3, 1], duration: 420, ease: "outQuad" } as const;
      const go = { duration: 620, ease: "inOutQuart" } as const;
      tl = createTimeline({ loop: true, loopDelay: 300, autoplay: false })
        .add(agent, { ...step(8, 0), ...go })
        .add(wall(10, 2), hit, "-=140")
        .add(agent, { ...step(8, -1), ...go }, "-=200")
        .add(wall(9, 0), hit, "-=140")
        .add(agent, { ...step(3, 1), ...go }, "-=200")
        .add(wall(4, 4), hit, "-=140")
        .add(agent, { ...step(0, 0), ...go }, "-=200")
        .add(wall(0, 2), hit, "-=140");
    }

    const seen = new IntersectionObserver(([e]) => (e.isIntersecting ? tl.play() : tl.pause()), { threshold: 0.4 });
    seen.observe(svg);
    return () => {
      seen.disconnect();
      tl.revert();
    };
  }, [id]);

  return (
    <svg ref={ref} viewBox={`-3 -3 ${COLS * PITCH + 2} ${ROWS * PITCH + 2}`} className="w-full max-w-[210px] overflow-visible text-ink" aria-hidden="true">
      {CELLS.map((c) => {
        const l = look(id, c);
        if (l === "none") return null;
        const outline = l === "outline";
        return (
          <rect
            key={c.i}
            data-c={c.i}
            x={c.x * PITCH + (outline ? 0.6 : 0)}
            y={c.y * PITCH + (outline ? 0.6 : 0)}
            width={outline ? SIZE - 1.2 : SIZE}
            height={outline ? SIZE - 1.2 : SIZE}
            rx={2}
            fill={outline ? "none" : "currentColor"}
            stroke={outline ? (id === "aegisq" ? "var(--line-strong)" : "currentColor") : undefined}
            strokeWidth={outline ? 1.2 : undefined}
            opacity={l === "faint" ? 0.12 : 1}
            style={{ transformBox: "fill-box", transformOrigin: "center" }}
          />
        );
      })}
      {id === "sandbox" && <rect data-agent x={PITCH} y={2 * PITCH} width={SIZE} height={SIZE} rx={2} fill="none" stroke="currentColor" strokeWidth={1.6} />}
    </svg>
  );
}
