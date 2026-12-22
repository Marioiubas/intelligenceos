import type { ReactNode } from "react";
import { MarkFigure } from "./mark-figure";

/** A page title with the mark beside it, its cells set by `mark` (see MarkFigure). */
export function PageIntro({ title, mark, children }: { title: ReactNode; mark: [c: number, r: number]; children: ReactNode }) {
  return (
    <section data-anim-hero className="wrap grid items-end gap-12 pt-16 pb-20 lg:grid-cols-[minmax(0,1fr)_300px] lg:pt-24">
      <div>
        <h1 data-anim="words" className="display-xl max-w-[13ch] text-ink">{title}</h1>
        <div data-anim="rise" data-delay="450" className="lede mt-8 max-w-[40rem]">{children}</div>
      </div>
      <div className="hidden lg:block">
        <MarkFigure c={mark[0]} r={mark[1]} />
      </div>
    </section>
  );
}

export function Section({ id, title, intro, children, tinted }: { id?: string; title: ReactNode; intro?: ReactNode; children: ReactNode; tinted?: boolean }) {
  return (
    <section id={id} className={[tinted && "border-y border-line bg-surface", id && "scroll-mt-16"].filter(Boolean).join(" ") || undefined}>
      <div className="wrap py-20 lg:py-28">
        <div className="grid gap-6 lg:grid-cols-[minmax(0,0.85fr)_minmax(0,1.15fr)]">
          <h2 data-anim="words" className="headline">{title}</h2>
          {intro && <div data-anim="rise" className="lede max-w-[42rem]">{intro}</div>}
        </div>
        <div className="mt-12 lg:mt-16">{children}</div>
      </div>
    </section>
  );
}

export function CodeBlock({ children }: { children: string }) {
  return <pre className="overflow-x-auto rounded-panel border border-line bg-sunken p-5 font-mono text-[13px] leading-relaxed text-ink-2">{children}</pre>;
}
