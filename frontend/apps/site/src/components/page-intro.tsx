import type { ReactNode } from "react";

export function PageIntro({ title, children }: { title: ReactNode; children: ReactNode }) {
  return (
    <section data-anim-hero className="mx-auto max-w-[1200px] px-5 pt-16 pb-14 sm:px-8 lg:pt-24">
      <h1 data-anim="words" className="display max-w-[16ch] text-ink">{title}</h1>
      <div data-anim="rise" data-delay="450" className="lede mt-7 max-w-[38rem]">{children}</div>
    </section>
  );
}

export function Section({ id, title, intro, children, tinted }: { id?: string; title: ReactNode; intro?: ReactNode; children: ReactNode; tinted?: boolean }) {
  return (
    <section id={id} className={[tinted && "border-y border-line bg-surface", id && "scroll-mt-16"].filter(Boolean).join(" ") || undefined}>
      <div className="mx-auto max-w-[1200px] px-5 py-20 sm:px-8">
        <div className="grid gap-6 lg:grid-cols-[minmax(0,0.85fr)_minmax(0,1.15fr)]">
          <h2 data-anim="words" className="headline">{title}</h2>
          {intro && <div data-anim="rise" className="lede">{intro}</div>}
        </div>
        <div className="mt-12">{children}</div>
      </div>
    </section>
  );
}

export function CodeBlock({ children }: { children: string }) {
  return <pre className="overflow-x-auto rounded-panel border border-line bg-sunken p-5 font-mono text-[13px] leading-relaxed text-ink-2">{children}</pre>;
}
