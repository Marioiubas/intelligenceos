"use client";
import Link from "next/link";
import { useRef } from "react";
import { CountUp, Stagger } from "@/components/motion/motion";
import { PostureDial, useLandingPulse } from "@/components/overview/posture-dial";
import { ArrowUpRight } from "lucide-react";
import { EvidenceChip } from "@/components/evidence/evidence-inspector";
import { PageHeader } from "@/components/shell/page-header";
import { Panel, Skeleton } from "@/components/ui/primitives";
import { QueryView } from "@/components/ui/query-view";
import { LocationGlyph, SourceStamp, VerdictBadge, VerdictGlyph, verdictText } from "@/components/ui/status";
import { cn } from "@/lib/cn";
import { num, pct, relFor, usd } from "@/lib/format";
import { useStudio } from "@/lib/hooks/use-studio";
import { ENGINE_LABEL, type Engine } from "@/lib/services/capabilities";
import { countedStatus, type PostureEntry, type Verdict } from "@/lib/services/schemas";

const ENGINE_ROWS: { engine: Engine; job: string; href: string }[] = [
  { engine: "intelos", job: "Task evaluations and training lineage", href: "/models" },
  { engine: "neuralsurgeon", job: "Training-run checks", href: "/training" },
  { engine: "codeproof", job: "Code and acceptance verification", href: "/evaluations" },
  { engine: "computemesh", job: "Jobs on your own machines", href: "/infrastructure" },
  { engine: "aegisq", job: "Cryptography inventory", href: "/security" },
];

const SLICE = [
  { label: "Inspect the computers in your mesh", href: "/infrastructure" },
  { label: "Register a model and pin its weights", href: "/models?register=1" },
  { label: "Deploy it behind an alias, or connect an endpoint", href: "/models" },
  { label: "Test it in the playground and read the routing decision", href: "/playground" },
  { label: "Inspect the training runs behind it", href: "/training" },
  { label: "Review the verification evidence", href: "/evaluations" },
  { label: "Inspect the cryptography inventory findings", href: "/security" },
];

const pctOne = (n: number) => pct(n, 1);

/** The verdict word, with its glyph landing once the dial has drawn. */
function VerdictHeading({ verdict }: { verdict: Verdict }) {
  const glyph = useRef<HTMLSpanElement>(null);
  useLandingPulse(glyph);
  return (
    <div className={cn("flex items-center gap-2.5", verdictText(verdict))}>
      <span ref={glyph} className="inline-flex">
        <VerdictGlyph verdict={verdict} className="size-6" />
      </span>
      <span className="text-3xl font-semibold tracking-tight capitalize">{verdict}</span>
    </div>
  );
}

function summarize(entries: PostureEntry[]) {
  const c: Record<Verdict, number> = { pass: 0, fail: 0, inconclusive: 0, info: 0 };
  for (const e of entries) c[countedStatus(e)]++;
  return c;
}

export default function Overview() {
  const posture = useStudio("posture");
  const deployments = useStudio("deployments");
  const usage = useStudio("usage");
  const ledger = useStudio("ledger", { limit: 8 });
  const demo = posture.data?.source === "demo";

  return (
    <>
      <PageHeader
        title="Overview"
        description="Where every model, run, report and scan stands, read from the evidence ledger. A subject counts as passing only while its newest evidence passes and is still current."
        capabilities={["posture", "deployments", "usage", "ledger"]}
      />

      {/* Posture: the one thing this page exists to say */}
      <QueryView query={posture} loading={<Skeleton className="h-56" />}>
        {(p, meta) => {
          // Operational evidence decides the headline verdict. Simulation
          // evidence (Chronos) keeps its own verdict and is shown apart: it
          // never makes the operational posture pass or fail.
          const ops = p.entries.filter((e) => e.group !== "simulation");
          const sims = p.entries.filter((e) => e.group === "simulation");
          const simVerdict = p.groups?.simulation.verdict;
          const c = summarize(ops);
          const attention = p.entries.filter((e) => countedStatus(e) === "fail" || countedStatus(e) === "inconclusive" || e.contract_error);
          return (
            <section aria-labelledby="posture-title" className="relative overflow-hidden rounded-panel border border-line bg-surface">
              <div className="grid gap-0 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)]">
                <div className="border-b border-line p-5 lg:border-r lg:border-b-0">
                  <div className="flex items-center justify-between">
                    <h2 id="posture-title" className="text-xs font-medium text-muted">
                      {p.verdict_scope === "operational" ? "Operational posture" : "Workspace posture"}
                    </h2>
                    <SourceStamp source={meta.source} note={meta.note} />
                  </div>
                  <div className="mt-4 flex items-center gap-5">
                    <PostureDial entries={ops} />
                    <div className="min-w-0">
                      <VerdictHeading verdict={p.verdict} />
                      <p className="mt-2 max-w-[34ch] text-sm text-ink-2">
                        {c.fail > 0 ? `${c.fail} subject${c.fail > 1 ? "s" : ""} failing` : "Nothing failing"}
                        {c.inconclusive > 0 && `, ${c.inconclusive} inconclusive`}, {c.pass} passing, across {ops.length} subjects with operational evidence.
                        {ops.length === 0 && sims.length > 0 && " Simulations never establish operational correctness."}
                      </p>
                    </div>
                  </div>
                  <Stagger kind="grow" step={120} delay={200} className="mt-5 flex h-2 overflow-hidden rounded-full bg-sunken" aria-hidden>
                    {(["fail", "inconclusive", "pass", "info"] as Verdict[]).map((v) =>
                      c[v] ? <div key={v} className={cn("h-full", { pass: "bg-pass", fail: "bg-fail", inconclusive: "bg-inconclusive", info: "bg-line-strong" }[v])} style={{ width: `${(c[v] / ops.length) * 100}%` }} /> : null,
                    )}
                  </Stagger>
                  <dl className="mt-5 space-y-2.5">
                    {ENGINE_ROWS.map((row, ri) => {
                      const es = ops.filter((e) => e.source === row.engine);
                      return (
                        <div key={row.engine} className="flex items-center gap-3">
                          <dt className="w-[132px] shrink-0">
                            <Link href={row.href} className="text-sm text-ink hover:underline">
                              {ENGINE_LABEL[row.engine]}
                            </Link>
                          </dt>
                          <Stagger as="dd" kind="pop" delay={500 + ri * 90} step={45} className="flex min-w-0 flex-wrap gap-1">
                            {es.length === 0 ? (
                              <span className="text-xs text-faint">No evidence yet</span>
                            ) : (
                              es.map((e) => <EvidenceChip key={e.seq} seq={e.seq} verdict={countedStatus(e)} />)
                            )}
                          </Stagger>
                        </div>
                      );
                    })}
                  </dl>
                  {(sims.length > 0 || (p.groups?.simulation.subjects ?? 0) > 0) && (
                    <div className="mt-5 border-t border-line pt-4" data-testid="simulation-posture">
                      <div className="flex items-center gap-3">
                        <h3 className="w-[132px] shrink-0 text-sm text-ink">
                          <Link href="/ledger?source=chronos" className="hover:underline">
                            {ENGINE_LABEL.chronos} simulations
                          </Link>
                        </h3>
                        {simVerdict && <VerdictBadge verdict={simVerdict} />}
                        <div className="flex min-w-0 flex-wrap gap-1">
                          {sims.map((e) => (
                            <EvidenceChip key={e.seq} seq={e.seq} verdict={countedStatus(e)} />
                          ))}
                        </div>
                      </div>
                      <p className="mt-2 text-xs text-muted">Simulated, not observed: results about a model in logical time. Their own verdict; never part of the operational one.</p>
                    </div>
                  )}
                </div>
                <div className="p-5">
                  <h2 className="text-xs font-medium text-muted">Needs attention</h2>
                  {attention.length === 0 ? (
                    <p className="mt-3 text-sm text-muted">Every subject with evidence is passing and current.</p>
                  ) : (
                    <Stagger as="ul" kind="slide" delay={300} step={70} className="mt-2 divide-y divide-line">
                      {attention.map((e) => (
                        <li key={e.seq} className="flex items-start gap-3 py-2.5">
                          <VerdictGlyph verdict={countedStatus(e)} className={cn("mt-1", verdictText(countedStatus(e)))} />
                          <div className="min-w-0 flex-1">
                            <p className="text-sm leading-snug text-ink">{e.title}</p>
                            <p className="mt-0.5 text-xs text-muted">
                              {e.group === "simulation" ? <span>Simulated, not observed. </span> : null}
                              {e.stale ? <span className="text-inconclusive">Stale: {e.stale}. </span> : null}
                              {e.contract_error ? <span className="text-inconclusive">Contract: {e.contract_error}. </span> : null}
                              {ENGINE_LABEL[e.source as Engine] ?? e.source} · {relFor(e.recorded_at, demo)}
                            </p>
                          </div>
                          <EvidenceChip seq={e.seq} />
                        </li>
                      ))}
                    </Stagger>
                  )}
                </div>
              </div>
            </section>
          );
        }}
      </QueryView>

      <div className="mt-5 grid gap-5 xl:grid-cols-3">
        <Panel title="Deployments" description="Aliases your applications call. Each points at a model with passing evidence for its task." actions={<SourceStamp source={deployments.data?.source} />} flush className="xl:col-span-2">
          <QueryView query={deployments}>
            {(d) => (
              <table className="w-full text-sm">
                <thead>
                  <tr className="border-b border-line text-left text-xs text-muted">
                    <th className="px-4 py-2 font-medium">Alias</th>
                    <th className="px-3 py-2 font-medium">Model</th>
                    <th className="px-3 py-2 font-medium">Task</th>
                    <th className="px-4 py-2 text-right font-medium">Evidence</th>
                  </tr>
                </thead>
                <Stagger as="tbody" kind="rise" step={60}>
                  {Object.values(d.current).map((dep) => (
                    <tr key={dep.alias} className="border-b border-line last:border-0">
                      <td className="px-4 py-2.5 font-mono text-xs">{dep.alias}</td>
                      <td className="px-3 py-2.5">
                        <Link href={`/models/${encodeURIComponent(dep.model)}`} className="hover:underline">
                          {dep.model}
                        </Link>
                      </td>
                      <td className="px-3 py-2.5 text-muted">{dep.task ?? "any"}</td>
                      <td className="px-4 py-2.5 text-right">
                        <EvidenceChip seq={dep.seq} label="deploy" />
                      </td>
                    </tr>
                  ))}
                </Stagger>
              </table>
            )}
          </QueryView>
        </Panel>

        <Panel title="Where requests ran" description="Gateway decisions recorded in the ledger." actions={<SourceStamp source={usage.data?.source} />}>
          <QueryView query={usage}>
            {(u) => {
              const total = Object.values(u.by_location).reduce((a, b) => a + b, 0) || 1;
              return (
                <div>
                  <div className="flex items-baseline justify-between">
                    {u.owned_share == null ? <span className="text-2xl font-semibold">—</span> : <CountUp value={u.owned_share} format={pctOne} className="text-2xl font-semibold tracking-tight" />}
                    <span className="text-xs text-muted">on owned hardware</span>
                  </div>
                  <Stagger kind="grow" step={140} className="mt-3 flex h-6 overflow-hidden rounded-control border border-line" aria-hidden>
                    {(["owned", "confidential", "external"] as const).map((l) =>
                      u.by_location[l] ? (
                        <div key={l} className={cn("h-full text-ink-2", l === "owned" && "bg-ink-2", l === "confidential" && "hatch", l === "external" && "bg-surface")} style={{ width: `${(u.by_location[l] / total) * 100}%` }} />
                      ) : null,
                    )}
                  </Stagger>
                  <ul className="mt-3 space-y-1.5 text-sm">
                    {(["owned", "confidential", "external"] as const).map((l) => (
                      <li key={l} className="flex items-center gap-2">
                        <LocationGlyph location={l} />
                        <span className="capitalize text-ink-2">{l}</span>
                        <CountUp value={u.by_location[l] ?? 0} format={num} className="ml-auto text-muted" />
                      </li>
                    ))}
                    <li className="flex items-center gap-2 border-t border-line pt-1.5">
                      <span className="text-ink-2">Refused by policy</span>
                      <CountUp value={u.by_decision.refused ?? 0} format={num} className="ml-auto text-muted" />
                    </li>
                  </ul>
                  <p className="mt-3 text-xs text-muted">
                    {num(u.requests)} requests · {usd(u.usd)} external spend
                  </p>
                </div>
              );
            }}
          </QueryView>
        </Panel>
      </div>

      <div className="mt-5 grid gap-5 xl:grid-cols-3">
        <Panel title="Latest evidence" actions={<Link href="/ledger" className="inline-flex items-center gap-1 text-xs text-muted hover:text-ink">Open ledger <ArrowUpRight size={12} /></Link>} flush className="xl:col-span-2">
          <QueryView query={ledger}>
            {(rows, meta) => (
              <Stagger as="ul" kind="slide" step={50} className="divide-y divide-line">
                {rows.map((r) => (
                  <li key={r.seq} className="flex items-center gap-3 px-4 py-2.5">
                    <EvidenceChip seq={r.seq} verdict={r.status} />
                    <span className="min-w-0 flex-1 truncate text-sm text-ink-2">{r.title}</span>
                    <span className="shrink-0 text-xs text-faint">{relFor(r.recorded_at, meta.source === "demo")}</span>
                  </li>
                ))}
              </Stagger>
            )}
          </QueryView>
        </Panel>

        <Panel title="Pilot path" description="The vertical slice, end to end. Each step opens the page that does it.">
          <Stagger as="ol" kind="slide" step={60} delay={150} className="space-y-1">
            {SLICE.map((s, i) => (
              <li key={s.href + i}>
                <Link href={s.href} className="group flex items-start gap-3 rounded-control px-2 py-1.5 hover:bg-sunken">
                  <span className="mt-px grid size-5 shrink-0 place-items-center rounded-full border border-line-strong font-mono text-2xs text-muted group-hover:border-ink group-hover:text-ink">{i + 1}</span>
                  <span className="text-sm text-ink-2 group-hover:text-ink">{s.label}</span>
                </Link>
              </li>
            ))}
          </Stagger>
        </Panel>
      </div>
      {posture.data?.source === "demo" && (
        <p className="mt-6 text-xs text-faint">
          Showing the Northwind Freight demonstration workspace. Every figure on this page is synthetic. <VerdictBadge verdict="info" size="sm" label="Demo" className="ml-1 align-middle" />
        </p>
      )}
    </>
  );
}
