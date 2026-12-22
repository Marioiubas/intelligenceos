/**
 * The mark beside a page title, with its cells in the proportions of what the
 * page is about: c and r place the crossing, in percent. Decorative.
 */
export function MarkFigure({ c, r }: { c: number; r: number }) {
  return (
    <div data-anim="mark" aria-hidden="true" className="mark-figure" style={{ ["--c" as string]: c, ["--r" as string]: r }}>
      <span data-cell="owned" />
      <span data-cell="confidential" />
      <span data-cell="external" />
      <span data-cell="ledger">
        {Array.from({ length: Math.max(2, Math.round((100 - r) / 9)) }, (_, i) => (
          <span key={i} className="shrink-0" />
        ))}
      </span>
    </div>
  );
}
