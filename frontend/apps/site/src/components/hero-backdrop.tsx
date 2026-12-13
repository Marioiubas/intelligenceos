"use client";
/**
 * The hero backdrop: a Vanta NET field of linked points, a quiet picture of
 * machines joined into one mesh. Loaded only on wide screens for visitors
 * who allow motion, recoloured with the theme, and torn down off screen.
 */
import { useEffect, useRef } from "react";

const css = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const hex = (c: string) => Number.parseInt(c.replace("#", ""), 16);

export function HeroBackdrop() {
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const el = ref.current;
    if (!el || matchMedia("(prefers-reduced-motion: reduce)").matches || !matchMedia("(min-width: 768px)").matches) return;
    let effect: { destroy(): void; setOptions(o: Record<string, unknown>): void } | null = null;
    let cancelled = false;

    const start = async () => {
      if (effect || cancelled) return;
      const [THREE, { default: NET }] = await Promise.all([import("three"), import("vanta/dist/vanta.net.min")]);
      if (cancelled || effect) return;
      effect = NET({
        el,
        THREE,
        mouseControls: true,
        touchControls: false,
        gyroControls: false,
        color: hex(css("--ink-2")),
        backgroundColor: hex(css("--paper")),
        backgroundAlpha: 0,
        points: 8,
        maxDistance: 21,
        spacing: 19,
        showDots: true,
      });
    };
    const stop = () => {
      effect?.destroy();
      effect = null;
    };

    const seen = new IntersectionObserver(([e]) => (e.isIntersecting ? start() : stop()));
    seen.observe(el);
    const theme = new MutationObserver(() => effect?.setOptions({ color: hex(css("--ink-2")), backgroundColor: hex(css("--paper")) }));
    theme.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });

    return () => {
      cancelled = true;
      seen.disconnect();
      theme.disconnect();
      stop();
    };
  }, []);

  return (
    <div
      ref={ref}
      aria-hidden="true"
      className="pointer-events-auto absolute inset-0 -z-10 opacity-[0.22] [mask-image:radial-gradient(ellipse_70%_80%_at_30%_40%,black,transparent)] dark:opacity-30"
    />
  );
}
