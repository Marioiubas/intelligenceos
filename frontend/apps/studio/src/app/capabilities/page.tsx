"use client";
import Link from "next/link";
import { PageHeader } from "@/components/shell/page-header";
import { Panel } from "@/components/ui/primitives";
import { MaturityBadge } from "@/components/ui/status";
import { CAPABILITIES, ENGINE_LABEL, ENGINE_VERSION, MATURITY_HELP, MATURITY_LABEL, type Engine, type Maturity } from "@/lib/services/capabilities";

const ORDER: Maturity[] = ["live", "bridge", "experimental", "design-only", "review-gated"];
const ENGINES: Engine[] = ["intelos", "computemesh", "neuralsurgeon", "codeproof", "aegisq", "sandbox"];

export default function Capabilities() {
  const counts = ORDER.map((m) => [m, CAPABILITIES.filter((c) => c.maturity === m).length] as const);
  return (
    <>
      <PageHeader
        title="Mock vs live report"
        description="Every capability the Studio shows, what it is backed by today, and what it is waiting for. The maturity badges across the Studio come from this register, so a page cannot claim more than is listed here."
      />
      <Panel className="mb-5">
        <div className="grid gap-4 md:grid-cols-5">
          {counts.map(([m, n]) => (
            <div key={m}>
              <div className="flex items-center gap-2">
                <MaturityBadge maturity={m} withHelp={false} />
                <span className="text-lg font-semibold tabular-nums">{n}</span>
              </div>
              <p className="mt-1.5 text-xs text-muted">{MATURITY_HELP[m]}</p>
            </div>
          ))}
        </div>
      </Panel>
      <div className="space-y-5">
        {ENGINES.map((e) => (
          <Panel key={e} flush title={`${ENGINE_LABEL[e]} ${ENGINE_VERSION[e]}`}>
            <div className="overflow-x-auto">
              <table className="w-full text-sm">
                <thead>
                  <tr className="text-left text-xs text-muted">
                    <th className="px-4 py-2 font-normal">Capability</th>
                    <th className="px-4 py-2 font-normal">Maturity</th>
                    <th className="px-4 py-2 font-normal">Backed by</th>
                    <th className="px-4 py-2 font-normal">Waiting for</th>
                  </tr>
                </thead>
                <tbody>
                  {CAPABILITIES.filter((c) => c.engine === e)
                    .sort((a, b) => ORDER.indexOf(a.maturity) - ORDER.indexOf(b.maturity))
                    .map((c) => (
                      <tr key={c.id} className="border-t border-line align-top">
                        <td className="px-4 py-2.5">
                          {c.route ? (
                            <Link href={c.route} className="text-ink hover:underline">
                              {c.label}
                            </Link>
                          ) : (
                            <span className="text-ink">{c.label}</span>
                          )}
                        </td>
                        <td className="px-4 py-2.5 whitespace-nowrap">
                          <MaturityBadge maturity={c.maturity} withHelp={false} />
                          <span className="sr-only">{MATURITY_LABEL[c.maturity]}</span>
                        </td>
                        <td className="px-4 py-2.5 text-ink-2">{c.basis}</td>
                        <td className="px-4 py-2.5 text-muted">{c.blockedBy ?? "—"}</td>
                      </tr>
                    ))}
                </tbody>
              </table>
            </div>
          </Panel>
        ))}
      </div>
    </>
  );
}
