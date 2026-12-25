import type { ReactNode } from "react";

/** Dated entries down a rule that inks in as you scroll (page-motion, "track"). */
export function Timeline({ data }: { data: { title: string; content: ReactNode }[] }) {
  return (
    <ol className="relative space-y-14 pl-9 md:space-y-20 md:pl-0">
      <li aria-hidden="true" className="absolute inset-y-0 left-[5px] m-0 w-0.5 list-none bg-line md:left-[calc(28%+5px)]">
        <span data-anim="track" data-axis="y" className="block size-full bg-ink" />
      </li>
      {data.map((d) => (
        <li key={d.title} className="relative md:grid md:grid-cols-[28%_minmax(0,1fr)]">
          <h3 className="text-2xl font-medium tracking-tight text-ink md:sticky md:top-28 md:self-start lg:text-3xl">{d.title}</h3>
          <span aria-hidden="true" className="absolute top-2.5 -left-9 size-3 rounded-[3px] bg-ink ring-[6px] ring-paper md:left-[28%]" />
          <div className="mt-4 md:mt-0 md:pl-14">{d.content}</div>
        </li>
      ))}
    </ol>
  );
}
