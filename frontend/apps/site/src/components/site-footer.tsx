import { ENGINES, Mark } from "@intelos/brand";
import Link from "next/link";
import { NAV } from "@/lib/site";

export function SiteFooter() {
  return (
    <footer className="mt-24 border-t border-line">
      <div className="mx-auto grid max-w-[1200px] gap-10 px-5 py-12 sm:px-8 md:grid-cols-[1.4fr_1fr_1fr]">
        <div className="max-w-sm">
          <Mark size={22} className="text-ink" />
          <p className="mt-4 text-[15px] text-muted">
            Infrastructure for companies to own their AI. We would rather refuse a request than send it somewhere your policy forbids, and rather say &ldquo;inconclusive&rdquo; than fake a pass.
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
          <h2 className="text-sm font-medium text-ink">Open-source engines</h2>
          <ul className="mt-3 space-y-2 text-[15px]">
            {ENGINES.map((e) => (
              <li key={e.id}>
                {e.repo ? (
                  <a href={e.repo} className="text-muted hover:text-ink">
                    {e.name}
                  </a>
                ) : (
                  <span className="text-faint">{e.name} (private until reviewed)</span>
                )}
              </li>
            ))}
          </ul>
        </div>
      </div>
      <div className="mx-auto max-w-[1200px] px-5 pb-10 text-sm text-faint sm:px-8">Nothing is sold yet. Every figure on this site comes from a recorded run or is labelled as a hypothesis.</div>
    </footer>
  );
}
