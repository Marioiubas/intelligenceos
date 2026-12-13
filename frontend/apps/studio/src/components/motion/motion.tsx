"use client";
import { animate, stagger } from "animejs";
import { useEffect, useRef, type HTMLAttributes, type ReactNode, type RefObject } from "react";
import { cn } from "@/lib/cn";
import { enter, enterAll, KIND, motionOK, settle, whenSeen, type MotionKind } from "@/lib/motion";

/** Plays `ref` in when it first comes into view. */
export function useEntrance(ref: RefObject<HTMLElement | null>, kind: MotionKind = "rise", delay = 0) {
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    if (!motionOK()) return settle(el);
    return whenSeen(el, (d) => enter(el, kind, d + delay));
  }, [ref, kind, delay]);
}

type StaggerProps = HTMLAttributes<HTMLElement> & {
  as?: "div" | "ul" | "ol" | "dl" | "dd" | "tbody" | "section";
  kind?: MotionKind;
  delay?: number;
  step?: number;
  children?: ReactNode;
};

/**
 * Plays its children in one after another when it comes into view, and plays
 * in any child added later (a list that refreshes, a new ledger entry).
 */
export function Stagger({ as = "div", kind = "rise", delay = 0, step = 55, className, children, ...rest }: StaggerProps) {
  const ref = useRef<HTMLElement>(null);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    if (!motionOK()) return settle(el);
    const stop = whenSeen(el, (d) => enterAll(el, Array.from(el.children) as HTMLElement[], kind, d + delay, step));
    const mo = new MutationObserver((records) => {
      if (!el.hasAttribute("data-entered")) return;
      const added = records.flatMap((r) => Array.from(r.addedNodes)).filter((n): n is HTMLElement => n instanceof HTMLElement);
      if (added.length) animate(added, { ...KIND[kind], delay: stagger(step), onComplete: (self) => self.revert() });
    });
    mo.observe(el, { childList: true });
    return () => {
      stop();
      mo.disconnect();
    };
  }, [kind, delay, step]);
  const Tag = as as "div";
  return (
    <Tag ref={ref as RefObject<HTMLDivElement>} data-stagger={kind} className={className} {...rest}>
      {children}
    </Tag>
  );
}

/**
 * A number that counts up to its value the first time it is seen. It renders
 * the final value, so without script, with reduced motion and for screen
 * readers it is always the real figure.
 */
export function CountUp({ value, format = (n: number) => String(Math.round(n)), delay = 0, duration = 1200, className }: { value: number; format?: (n: number) => string; delay?: number; duration?: number; className?: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const el = ref.current;
    const text = el?.firstChild;
    if (!el || !(text instanceof Text) || !motionOK() || !Number.isFinite(value)) return;
    const integer = Number.isInteger(value);
    const show = (v: number) => (text.data = format(integer ? Math.round(v) : v));
    const o = { v: 0 };
    show(0);
    let anim: ReturnType<typeof animate> | undefined;
    const stop = whenSeen(el, (d) => {
      anim = animate(o, { v: value, duration, delay: d + delay, ease: "outExpo", onUpdate: () => show(o.v), onComplete: () => show(value) });
    });
    return () => {
      stop();
      anim?.pause();
      show(value);
    };
  }, [value, format, delay, duration]);
  return (
    <span ref={ref} className={cn("tabular-nums", className)}>
      {format(value)}
    </span>
  );
}
