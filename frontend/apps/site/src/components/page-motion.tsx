"use client";
/**
 * Page motion, driven by anime.js. Server-rendered markup opts in with
 * data attributes, so pages stay server components:
 *
 *   data-anim="words"    headline: words rise out of a clip, staggered
 *   data-anim="rise"     block fades up
 *   data-anim="stagger"  each child fades up in turn
 *   data-anim="draw"     rule draws from the left
 *   data-anim="count"    number counts up to data-to (data-decimals,
 *                        data-prefix, data-grouped for thousands separators)
 *   data-anim="scramble" text resolves from scrambled characters
 *   data-anim="interval" score interval: bar, band and marker draw in
 *   data-anim="read"     a passage inks in word by word as it is scrolled
 *   data-anim="track"    a rule grows with the scroll (data-axis="y" for down)
 *   data-anim="mark"     the mark opens from equal cells to its own split
 *   data-anim="stop"     a request runs to a gate and is stopped there
 *
 * Inside [data-anim-hero] animations play on load (data-delay in ms);
 * everywhere else they play once when scrolled into view.
 *
 * Render it as the last child of each page, so it runs after that page has
 * hydrated: splitting text before hydration breaks React's markup match.
 *
 * The inline script in the layout adds html.motion-ok before first paint
 * only when the visitor allows motion, and removes it if this component
 * has not started within 3 s, so content is never left hidden.
 */
import { animate, createScope, createTimeline, onScroll, scrambleText, splitText, stagger, type Scope } from "animejs";
import { usePathname } from "next/navigation";
import { useEffect } from "react";

declare global {
  interface Window {
    __motionReady?: boolean;
  }
}

const EASE = "outExpo";

export function PageMotion() {
  const path = usePathname();

  useEffect(() => {
    window.__motionReady = true;
    const html = document.documentElement;
    const main = document.getElementById("main");
    if (!main || !html.classList.contains("motion-ok")) return;

    let scope: Scope | null = createScope({ root: main }).add(() => {
      main.querySelectorAll<HTMLElement>("[data-anim]").forEach((el) => {
        const hero = el.closest("[data-anim-hero]");
        const delay = Number(el.dataset.delay ?? 0);
        const autoplay = hero ? true : onScroll({ target: el, enter: "bottom-=60 top", repeat: false });
        const kind = el.dataset.anim;

        if (kind === "words") {
          const split = splitText(el, { words: { wrap: "clip" } });
          // Room for descenders: the clip is tighter than the letters at display sizes.
          split.words.forEach((w) => Object.assign(w.parentElement!.style, { paddingBottom: "0.2em", marginBottom: "-0.2em" }));
          el.style.opacity = "1";
          animate(split.words, { y: ["125%", "0%"], duration: 1100, delay: stagger(55, { start: delay }), ease: EASE, autoplay });
        } else if (kind === "rise") {
          animate(el, { opacity: [0, 1], y: [28, 0], duration: 900, delay, ease: "outQuart", autoplay });
        } else if (kind === "stagger") {
          animate(Array.from(el.children), { opacity: [0, 1], y: [22, 0], duration: 800, delay: stagger(90, { start: delay }), ease: "outQuart", autoplay });
        } else if (kind === "draw") {
          animate(el, { scaleX: [0, 1], duration: 1000, delay, ease: "inOutQuart", autoplay });
        } else if (kind === "count") {
          const to = Number(el.dataset.to);
          const decimals = Number(el.dataset.decimals ?? 0);
          const prefix = el.dataset.prefix ?? "";
          const fmt = (v: number) =>
            prefix + (el.dataset.grouped !== undefined ? v.toLocaleString("en-US", { minimumFractionDigits: decimals, maximumFractionDigits: decimals }) : v.toFixed(decimals));
          const n = { v: 0 };
          el.textContent = fmt(0);
          animate(n, { v: to, duration: 1600, delay, ease: EASE, autoplay, onUpdate: () => (el.textContent = fmt(n.v)) });
        } else if (kind === "scramble") {
          animate(el, { innerHTML: scrambleText({ chars: "blocks", duration: 700 }), delay, autoplay });
        } else if (kind === "read") {
          const { words } = splitText(el, { words: true });
          const lit = onScroll({ target: el, enter: "bottom-=12% top", leave: "center bottom", sync: 0.7 });
          animate(words, { opacity: [0.2, 1], duration: 300, delay: stagger(60), ease: "linear", autoplay: lit });
        } else if (kind === "track") {
          const axis = el.dataset.axis === "y" ? "scaleY" : "scaleX";
          const run = onScroll({ target: el.parentElement!, enter: "bottom-=25% top", leave: "center bottom", sync: 0.7 });
          animate(el, { [axis]: [0, 1], ease: "linear", autoplay: run });
        } else if (kind === "mark") {
          const to = getComputedStyle(el);
          const c = Number(to.getPropertyValue("--c"));
          const r = Number(to.getPropertyValue("--r"));
          createTimeline({ autoplay, delay: 250 })
            .add(el.querySelectorAll("[data-cell]"), { scale: [0.4, 1], opacity: [0, 1], duration: 800, delay: stagger(70), ease: EASE })
            .add(el, { "--c": [50, c], "--r": [50, r], duration: 1300, ease: "inOutQuart" }, "-=450")
            .add(el.querySelectorAll("[data-cell=ledger] > span"), { scaleX: [0, 1], duration: 600, delay: stagger(110), ease: "outQuart" }, "-=900");
        } else if (kind === "stop") {
          const part = (name: string) => el.querySelector<HTMLElement>(`[data-part=${name}]`)!;
          createTimeline({ autoplay, delay })
            .add(part("gate"), { scaleY: [0, 1], duration: 450, ease: EASE })
            .add(part("request"), { x: [-60, 0], opacity: [0, 1, 1], duration: 620, ease: "inQuad" }, "-=200")
            .add(part("gate"), { x: [0, 3, 0], backgroundColor: "var(--fail)", duration: 420, ease: "outQuad" })
            .add(part("request"), { x: [0, -9], duration: 520, ease: "outQuart" }, "<<");
        } else if (kind === "interval") {
          // One timeline per chart: a scroll observer drives a single animation.
          const width = el.getBoundingClientRect().width;
          const score = Number(el.dataset.score ?? 0.5);
          const part = (name: string) => el.querySelector<HTMLElement>(`[data-part=${name}]`)!;
          createTimeline({ autoplay, delay })
            .add(part("axis"), { scaleX: [0, 1], duration: 700, ease: "inOutQuart" })
            .add(part("bar"), { scaleY: [0, 1], duration: 500, ease: "outBack" }, "-=350")
            .add(part("dot"), { x: [-width * ((score - 0.5) / 0.5), 0], opacity: [0, 1], duration: 1300, ease: EASE }, "-=400")
            .add(part("band"), { scaleX: [0, 1], opacity: [0, 1], duration: 900, ease: EASE }, "-=900");
        }
      });
    });

    return () => {
      scope?.revert();
      scope = null;
    };
  }, [path]);

  return null;
}
