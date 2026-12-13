"use client";
import { animate, stagger, type AnimationParams } from "animejs";

/**
 * Studio motion, built on anime.js.
 *
 * The inline script in the layout adds `motion-ok` to <html> before first
 * paint when the visitor allows motion. CSS hides entering elements only
 * under that class, and the script drops it again if this module never
 * loads, so content can't stay hidden. With reduced motion nothing animates
 * and every element shows its final state.
 */
if (typeof window !== "undefined") (window as unknown as { __studioMotion?: boolean }).__studioMotion = true;

export const motionOK = () => typeof document !== "undefined" && document.documentElement.classList.contains("motion-ok");

export type MotionKind = "rise" | "fade" | "pop" | "slide" | "grow";
export const KIND: Record<MotionKind, AnimationParams> = {
  rise: { opacity: [0, 1], y: [12, 0], duration: 620, ease: "outQuart" },
  fade: { opacity: [0, 1], duration: 500, ease: "outQuad" },
  pop: { opacity: [0, 1], scale: [0.55, 1], duration: 520, ease: "outBack" },
  slide: { opacity: [0, 1], x: [-10, 0], duration: 520, ease: "outQuart" },
  grow: { scaleX: [0, 1], duration: 850, ease: "inOutQuart" },
};

/* Elements that come into view in the same frame play in one staggered wave. */
let batch: ((delay: number) => void)[] = [];
let frame = 0;
function flush() {
  const jobs = batch;
  batch = [];
  frame = 0;
  jobs.forEach((run, i) => run(Math.min(i, 8) * 70));
}

/** Runs `play` once, when `el` first scrolls into view. Returns a cleanup. */
export function whenSeen(el: Element, play: (delay: number) => void) {
  const io = new IntersectionObserver(
    (entries) => {
      if (!entries.some((e) => e.isIntersecting)) return;
      io.disconnect();
      batch.push(play);
      frame ||= requestAnimationFrame(flush);
    },
    { rootMargin: "0px 0px -32px 0px" },
  );
  io.observe(el);
  return () => io.disconnect();
}

export const settle = (el: Element) => el.setAttribute("data-entered", "");

/** Plays an element in, then hands its styles back to CSS. */
export function enter(el: HTMLElement, kind: MotionKind, delay = 0) {
  return animate(el, {
    ...KIND[kind],
    delay,
    onComplete: (self) => {
      settle(el);
      self.revert();
    },
  });
}

/** Plays children in one after another. */
export function enterAll(container: HTMLElement, targets: HTMLElement[], kind: MotionKind, delay = 0, step = 55) {
  if (!targets.length) return settle(container);
  animate(targets, {
    ...KIND[kind],
    delay: stagger(step, { start: delay }),
    onComplete: (self) => {
      settle(container);
      self.revert();
    },
  });
}
