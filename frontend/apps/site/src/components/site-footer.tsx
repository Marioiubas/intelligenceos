import { BRAND, ENGINES, Mark } from "@intelos/brand";
import Link from "next/link";
import { NAV } from "@/lib/site";

export function SiteFooter() {
  return (
    <footer className="border-t border-line">
      <div className="wrap grid gap-10 py-16 md:grid-cols-[1.4fr_1fr_1fr]">
        <div className="max-w-sm">
          <Mark size={56} className="text-ink" />
          <p className="mt-6 text-2xl font-medium tracking-tight text-ink">{BRAND.tagline}</p>
          <p className="mt-2 text-[15px] text-muted">
            {BRAND.description} We would rather refuse a request than send it somewhere your policy forbids, and rather say &ldquo;inconclusive&rdquo; than fake a pass.
          </p>
        </div>
        <div>
          <h2 className="text-sm font-medium text-ink">Site</h2>
          <ul className="mt-3 space-y-2 text-[15px]">
            {NAV.map((n) => (
              <li key={n.href}>
                <Link href={n.href} className="text-muted hover:text-ink">
                  {n.label}
                </Link>
              </li>
            ))}
          </ul>
        </div>
        <div>
          <h2 className="text-sm font-medium text-ink">Engines</h2>
          <ul className="mt-3 space-y-2 text-[15px]">
            {ENGINES.map((e) => (
              <li key={e.id}>
                {e.repo ? (
                  <a href={e.repo} className="text-muted hover:text-ink">
                    {e.capability} <span>({e.name})</span>
                  </a>
                ) : (
                  <span className="text-muted">{e.capability} ({e.name}, private until reviewed)</span>
                )}
              </li>
            ))}
          </ul>
        </div>
      </div>
      <div className="wrap pb-10 text-sm text-muted">Nothing is sold yet. Every figure on this site comes from a recorded run or is labelled as a hypothesis.</div>
    </footer>
  );
}
