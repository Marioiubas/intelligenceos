"use client";
/**
 * The hero: the Noetform mark at the size of the page, working as the
 * diagram it has always been. Solid is your hardware, hatched is a
 * confidential provider, outline is an external API, and the fourth cell is
 * the ledger. The gutters between the cells are the wires, and the crossing
 * is the gateway.
 *
 * On load the mark opens out to fill the stage. The visitor then picks a data
 * class and the cells resize: a location the policy closes gives its space
 * up. Requests of that class run along the gutters, stop at the crossing and
 * continue only into an open cell; one no model has earned stops there. Each
 * decision is written to the ledger cell.
 *
 * The class rules are those of examples/order-extraction/intelos.toml. The
 * requests are an illustration and the caption says so: no counts, times or
 * measurements appear. Layout per class is plain CSS (globals.css), so the
 * switch works without motion; anime.js only plays the change.
 */
import { animate, createTimeline, stagger, utils, type Timeline } from "animejs";
import Link from "next/link";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { canMove } from "@/lib/motion";

type Dest = "owned" | "confidential" | "external";
type DataClass = "restricted" | "confidential" | "public";

const CLASSES: { id: DataClass; label: string; open: Dest[]; says: string }[] = [
  { id: "restricted", label: "Restricted", open: ["owned"], says: "Runs on your hardware or not at all." },
  { id: "confidential", label: "Confidential", open: ["owned", "confidential"], says: "Your hardware, or a provider you have a contract with." },
  { id: "public", label: "Public", open: ["owned", "confidential", "external"], says: "Any location, if the model there has passed." },
];

const PLACE: Record<Dest, string> = { owned: "your hardware", confidential: "confidential provider", external: "external API" };

// Shown before motion starts, and for good when motion is off.
const FIRST_ROWS: { cls: string; to: Dest | null }[] = [
  { cls: "confidential", to: "owned" },
  { cls: "confidential", to: null },
  { cls: "confidential", to: "confidential" },
  { cls: "confidential", to: "owned" },
  { cls: "confidential", to: "owned" },
  { cls: "confidential", to: "confidential" },
  { cls: "confidential", to: "owned" },
];

const reason = (to: Dest | null) => (to ? "passing evaluation" : "no passing evaluation");
const POOL = 8;

export function MarkStage({ title, lede }: { title: ReactNode; lede: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const [cls, setCls] = useState<DataClass>("confidential");
  const clsRef = useRef<DataClass>("confidential");
  const resize = useRef<((next: DataClass) => void) | null>(null);
  const current = CLASSES.find((c) => c.id === cls)!;

  const choose = (next: DataClass) => {
    clsRef.current = next;
    resize.current?.(next);
    setCls(next);
  };

  useEffect(() => {
    const root = ref.current;
    if (!root) return;
    if (!canMove()) {
      root.dataset.still = "";
      return;
    }
    const gate = root.querySelector<HTMLElement>("[data-gate]")!;
    const cells = Array.from(root.querySelectorAll<HTMLElement>("[data-cell]"));
    const cell = (d: string) => root.querySelector<HTMLElement>(`[data-cell=${d}]`)!;
    const list = root.querySelector<HTMLElement>("[data-ledger]")!;
    const free = Array.from(root.querySelectorAll<HTMLElement>("[data-request]"));
    const live = new Set<Timeline>();

    const split = () => {
      const s = getComputedStyle(root);
      return { c: parseFloat(s.getPropertyValue("--c")), r: parseFloat(s.getPropertyValue("--r")) };
    };
    const track = { c: 50, r: 50 };
    const apply = () => {
      root.style.setProperty("--c", String(track.c));
      root.style.setProperty("--r", String(track.r));
    };
    const settle = () => ["--c", "--r"].forEach((v) => root.style.removeProperty(v));

    // 1. The mark opens out: equal cells, small and square, become the stage.
    // Real layout rather than a scale, so hatch and outline keep their weight.
    const target = split();
    const size = Math.min(210, root.clientWidth * 0.32);
    const inset = { x: (root.clientWidth - size) / 2, y: (root.clientHeight - size) / 2, g: size * 0.075 };
    const place = () => {
      root.style.setProperty("--px", `${inset.x}px`);
      root.style.setProperty("--py", `${inset.y}px`);
      root.style.setProperty("--gutter", `${inset.g}px`);
    };
    const gutter = parseFloat(getComputedStyle(root).columnGap);
    const placed = () => ["--px", "--py", "--gutter"].forEach((v) => root.style.removeProperty(v));
    place();
    apply();
    root.dataset.drawn = "";
    const intro = createTimeline()
      .add(inset, { x: 0, y: 0, g: gutter, duration: 1100, ease: "inOutQuint", onUpdate: place, onComplete: placed }, 60)
      .add(cells, { borderRadius: [`${size * 0.1}px`, "14px"], duration: 1100, ease: "inOutQuint" }, 60)
      .add(root.querySelectorAll("[data-stroke-intro]"), { opacity: [1, 1, 0], scaleX: [1, 1, 0], duration: 1300, ease: "inOutQuart" }, 60)
      .add(track, { c: target.c, r: target.r, duration: 1250, ease: "inOutQuart", onUpdate: apply, onComplete: settle }, 460)
      .add(root.querySelectorAll("[data-dest]"), { opacity: [0, 1], y: [10, 0], duration: 700, delay: stagger(110), ease: "outQuart" }, 1150)
      .add(list.children, { opacity: [0, 1], duration: 500, delay: stagger(60), ease: "outQuad" }, 1250);

    // 2. Requests. Each is one square cell running along a gutter.
    const pick = (): Dest | null => {
      const open = CLASSES.find((c) => c.id === clsRef.current)!.open;
      if (Math.random() < 0.16) return null; // no model has earned it: refused
      return open.length === 1 || Math.random() < 0.5 ? "owned" : open[Math.floor(Math.random() * open.length)];
    };

    const record = (to: Dest | null) => {
      const row = list.lastElementChild as HTMLElement;
      const [a, b, c] = Array.from(row.querySelectorAll<HTMLElement>("[data-t]"));
      a.textContent = clsRef.current;
      b.textContent = to ? PLACE[to] : "refused";
      c.textContent = reason(to);
      row.dataset.refused = String(!to);
      const h = row.offsetHeight;
      list.prepend(row);
      animate(list.children, { y: [-h, 0], duration: 520, ease: "outQuart" });
      animate(row, { opacity: [0, 1], duration: 420, ease: "outQuad" });
      animate(row.querySelector("[data-stroke]")!, { scaleX: [0, 1], duration: 620, ease: "outQuart" });
    };

    const send = () => {
      const dot = free.pop();
      if (!dot) return;
      const to = pick();
      const w = root.clientWidth;
      const h = root.clientHeight;
      const g = gate.offsetWidth;
      const d = dot.offsetWidth;
      const cx = gate.offsetLeft + (g - d) / 2;
      const cy = gate.offsetTop + (g - d) / 2;
      const from = [
        { x: -d, y: cy, span: cx },
        { x: cx, y: -d, span: cy },
        { x: w, y: cy, span: w - cx },
        { x: cx, y: h, span: h - cy },
      ][utils.random(0, 3)];
      const into = { owned: [-1, -1], confidential: [1, -1], external: [-1, 1] };
      const reach = g / 2 + (w < 640 ? 12 : 26);

      utils.set(dot, { x: from.x, y: from.y, opacity: 1, scale: 1, backgroundColor: "var(--ink)" });
      const tl = createTimeline({
        onComplete: () => {
          live.delete(tl);
          utils.set(dot, { opacity: 0 });
          free.push(dot);
        },
      }).add(dot, { x: cx, y: cy, duration: 500 + from.span * 1.5, ease: "inOutQuad" });
      if (to) {
        const [sx, sy] = into[to];
        tl.add(gate, { scale: [1, 1.35, 1], duration: 420, ease: "outQuad" }, "-=60")
          .call(() => record(to), "<")
          .add(dot, { x: cx + sx * reach, y: cy + sy * reach, backgroundColor: to === "owned" ? "var(--paper)" : "var(--ink)", duration: 460, ease: "outQuart" }, "-=160")
          .add(dot, { scale: [1, 2.1, 1], duration: 620, ease: "outElastic(1, .6)" }, "-=220");
        if (to === "confidential") tl.add(cell("confidential"), { "--shift": ["0px", "14px"], duration: 900, ease: "outQuart" }, "<<");
        tl.add(dot, { opacity: 0, duration: 420, ease: "inQuad" }, "+=220");
      } else {
        tl.add(gate, { backgroundColor: ["var(--fail)", "var(--ink)"], rotate: [0, 45, 0], duration: 900, ease: "outQuad" }, "-=20")
          .call(() => record(null), "<<")
          .add(dot, { backgroundColor: "var(--fail)", scale: [1, 0], duration: 480, ease: "inBack" }, "<<");
      }
      live.add(tl);
    };

    // 3. Changing class: requests in flight are dropped, then the cells move.
    let moving: { revert(): unknown } | null = null;
    resize.current = (next) => {
      live.forEach((t) => t.complete());
      const old = split();
      moving?.revert();
      settle();
      root.dataset.class = next;
      const now = split();
      Object.assign(track, old);
      apply();
      moving = animate(track, { c: now.c, r: now.r, duration: 1000, ease: "outElastic(1, .85)", onUpdate: apply, onComplete: settle });
    };

    // Requests run only while the stage is on screen and the tab is visible.
    let timer: ReturnType<typeof setInterval> | null = null;
    let onScreen = false;
    const sync = () => {
      const run = onScreen && !document.hidden;
      if (run && !timer) timer = setInterval(send, 760);
      else if (!run && timer) {
        clearInterval(timer);
        timer = null;
      }
    };
    const seen = new IntersectionObserver(([e]) => {
      onScreen = e.isIntersecting;
      sync();
    });
    const start = setTimeout(() => seen.observe(root), 2300);
    document.addEventListener("visibilitychange", sync);

    return () => {
      clearTimeout(start);
      seen.disconnect();
      document.removeEventListener("visibilitychange", sync);
      if (timer) clearInterval(timer);
      live.forEach((t) => t.revert());
      moving?.revert();
      intro.revert();
      placed();
      settle();
      resize.current = null;
      delete root.dataset.drawn;
    };
  }, []);

  const closed = (d: Dest) => !current.open.includes(d);

  return (
    <>
      <figure className="m-0">
        <div ref={ref} data-gateway data-class={cls} className="mark-stage">
          <div data-cell="owned" className="on-ink relative overflow-hidden flex flex-col justify-between gap-6 p-5 sm:p-9 lg:p-11">
            <h1 data-anim="words" data-delay="780" className="display-xl max-w-[13ch]">
              {title}
            </h1>
            <div data-dest className="absolute top-7 right-11 hidden text-right text-[15px] leading-[1.35] lg:block">
              <p className="font-medium">Your hardware</p>
              <p className="text-paper/65">Open to every class</p>
            </div>
            <div className="hidden items-end justify-between gap-x-10 md:grid xl:grid-cols-[minmax(0,31rem)_auto]">
              <p data-anim="rise" data-delay="1200" className="hidden max-w-[31rem] xl:block text-[16px] leading-[1.5] text-paper/75 min-[1500px]:text-[18px]">
                {lede}
              </p>
              <div data-anim="stagger" data-delay="1320" className="flex flex-wrap gap-3">
                <Link href="/company#pilot" className="btn bg-paper text-ink hover:bg-paper/85">
                  Start a pilot
                </Link>
                <Link href="/platform" className="btn border border-paper/35 text-paper hover:border-paper">
                  How it works
                </Link>
              </div>
            </div>
          </div>

          <div data-cell="confidential" data-closed={closed("confidential")} className="relative">
            <Label name="Confidential provider" closed={closed("confidential")} cls={cls} text="Only with a passing evaluation" upright />
          </div>

          <div data-cell="external" data-closed={closed("external")} className="relative">
            <Label name="External API" closed={closed("external")} cls={cls} text="Only with a passing evaluation" />
          </div>

          <div data-cell="ledger" className="@container relative overflow-hidden" aria-hidden="true">
            <span data-stroke-intro className="ledger-intro top-[26%] w-full" />
            <span data-stroke-intro className="ledger-intro top-[58%] w-[68%]" />
            <p data-dest className="mb-2 hidden text-[15px] font-medium text-ink md:block">
              Ledger
            </p>
            <ul data-ledger className="ledger-list font-mono text-[12px] leading-none">
              {FIRST_ROWS.map((r, i) => (
                <li key={i} data-refused={!r.to} className="ledger-row">
                  <span data-stroke className="ledger-stroke" />
                  <span data-t className="hidden text-muted @[25rem]:block">
                    {r.cls}
                  </span>
                  <span data-t className="hidden truncate md:block">
                    {r.to ? PLACE[r.to] : "refused"}
                  </span>
                  <span data-t className="hidden truncate text-right text-muted @[18rem]:block">
                    {reason(r.to)}
                  </span>
                </li>
              ))}
            </ul>
          </div>

          <span data-gate aria-hidden="true" />
          {Array.from({ length: POOL }, (_, i) => (
            <span key={i} data-request aria-hidden="true" />
          ))}
        </div>

        <figcaption data-legend className="mt-4 grid items-center gap-x-6 gap-y-4 md:grid-cols-[auto_minmax(0,1fr)] lg:grid-cols-[auto_minmax(0,1fr)_auto]">
          <fieldset className="flex flex-wrap items-center gap-x-4 gap-y-2">
            <legend className="contents">
              <span className="text-[15px] text-ink">Send data that is</span>
            </legend>
            <span className="segmented" style={{ ["--i" as string]: CLASSES.findIndex((c) => c.id === cls) }}>
              {CLASSES.map((c) => (
                <label key={c.id}>
                  <input type="radio" name="data-class" value={c.id} checked={cls === c.id} onChange={() => choose(c.id)} className="sr-only" />
                  <span>{c.label}</span>
                </label>
              ))}
            </span>
          </fieldset>
          <p aria-live="polite" className="text-[15px] text-ink-2">
            {current.says}
          </p>
          <p className="text-[13px] text-muted">An illustration of the routing rule, not live traffic.</p>
        </figcaption>
      </figure>
      <div className="mt-8 max-w-[44rem] px-2 sm:px-3 xl:hidden">
        <p className="lede">{lede}</p>
        <div className="mt-5 flex flex-wrap gap-3 md:hidden">
          <Link href="/company#pilot" className="btn bg-ink text-paper">
            Start a pilot
          </Link>
          <Link href="/platform" className="btn border border-line-strong text-ink">
            How it works
          </Link>
        </div>
      </div>
    </>
  );
}

function Label({ name, text, closed, cls, upright }: { name: string; text: string; closed: boolean; cls: DataClass; upright?: boolean }) {
  return (
    <div data-dest className={`cell-label ${upright ? "cell-label-upright" : ""}`}>
      <p className="font-medium text-ink">{name}</p>
      <p className="hidden text-muted md:block">{closed ? `Closed to ${cls} data` : text}</p>
    </div>
  );
}
