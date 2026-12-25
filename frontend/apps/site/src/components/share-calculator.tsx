"use client";
/**
 * The pricing page's worked example, adjustable: a million requests a month,
 * drawn as 100 cells of 10,000. Outline cells are rented (the external
 * pattern), solid cells run on an owned model (the owned pattern). Every
 * input is an assumption printed next to it; it is an example, not a quote.
 */
import { animate, stagger } from "animejs";
import { useEffect, useRef, useState } from "react";
import { canMove } from "@/lib/motion";
import { Slider } from "./earn-a-pass";

const REQUESTS = 1_000_000;
const RENTED = 0.02;
const OWNED = 0.003;
const FIXED = 1_000;
const cost = (share: number) => (REQUESTS * (100 - share) * RENTED) / 100 + (REQUESTS * share * OWNED) / 100 + (share > 0 ? FIXED : 0);
const usd = (v: number) => `$${Math.round(v).toLocaleString("en-US")}`;

export function ShareCalculator() {
  const [share, setShare] = useState(80);
  const total = cost(share);
  const today = cost(0);
  const figure = useRef<HTMLSpanElement>(null);
  const field = useRef<HTMLDivElement>(null);
  const shown = useRef({ v: total });
  const before = useRef(share);

  useEffect(() => {
    const el = figure.current;
    if (!el || !canMove()) {
      shown.current.v = total;
      return;
    }
    const a = animate(shown.current, { v: total, duration: 600, ease: "outExpo", onUpdate: () => (el.textContent = usd(shown.current.v)) });
    return () => {
      a.pause();
      el.textContent = usd(total);
    };
  }, [total]);

  // The cells that changed hands turn over, nearest the edge first.
  useEffect(() => {
    const from = before.current;
    before.current = share;
    if (from === share || !field.current || !canMove()) return;
    const cells = Array.from(field.current.children).slice(Math.min(from, share), Math.max(from, share));
    if (share < from) cells.reverse();
    const a = animate(cells, { rotateY: [90, 0], scale: [0.7, 1], duration: 460, delay: stagger(9), ease: "outBack(1.7)" });
    return () => {
      a.complete();
    };
  }, [share]);

  return (
    <div className="grid overflow-hidden rounded-panel border border-line-strong bg-surface lg:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
      <div className="flex flex-col gap-8 border-b border-line p-6 sm:p-9 lg:border-r lg:border-b-0">
        <div>
          <p className="text-[15px] text-muted">Monthly cost in this example</p>
          <p className="mt-2 text-[clamp(3rem,7vw,5.25rem)] leading-none font-medium tracking-[-0.055em] text-ink tabular-nums">
            <span ref={figure}>{usd(total)}</span>
          </p>
          <p className="mt-3 text-[15px] text-muted">
            {share === 0 ? "Everything rented, as today." : `Against ${usd(today)} with every request rented.`}
          </p>
        </div>
        <Slider label="Requests that move to an owned model" value={share} min={0} max={100} step={1} show={`${share}%`} onChange={setShare} />
        <dl className="mt-auto space-y-2 text-[15px]">
          {[
            ["Requests a month", REQUESTS.toLocaleString("en-US")],
            ["Rented, each", "$0.020"],
            ["Owned, each", "$0.003"],
            ["Fixed infrastructure, a month", usd(FIXED)],
          ].map(([a, b]) => (
            <div key={a} className="flex justify-between gap-4 border-t border-line pt-2">
              <dt className="text-muted">{a}</dt>
              <dd className="font-mono text-[14px] text-ink">{b}</dd>
            </div>
          ))}
        </dl>
      </div>
      <div className="flex flex-col justify-between gap-6 p-6 sm:p-9">
        <div ref={field} aria-hidden="true" className="grid grid-cols-10 gap-1.5 text-ink [perspective:900px] sm:gap-2">
          {Array.from({ length: 100 }, (_, i) => (
            <span key={i} className={`aspect-[1.35] rounded-[4px] ${i < share ? "loc-owned" : "loc-external text-line-strong"}`} />
          ))}
        </div>
        <p className="flex flex-wrap gap-x-6 gap-y-1 text-[13px] text-muted">
          <span className="inline-flex items-center gap-2">
            <span className="loc-owned size-3 rounded-[3px] text-ink" /> Your hardware
          </span>
          <span className="inline-flex items-center gap-2">
            <span className="loc-external size-3 rounded-[3px] text-line-strong" /> Rented
          </span>
          <span>Each cell is 10,000 requests.</span>
        </p>
      </div>
    </div>
  );
}
