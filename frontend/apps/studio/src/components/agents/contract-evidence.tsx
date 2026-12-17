"use client";
import Link from "next/link";
import { EvidenceChip } from "@/components/evidence/evidence-inspector";
import { Code, Empty, Figure, Mono, Panel } from "@/components/ui/primitives";
import { SourceStamp, VerdictBadge } from "@/components/ui/status";
import { cn } from "@/lib/cn";
import { relFor, short } from "@/lib/format";
import { describeContract } from "@/lib/services/agent-contracts";
import type { Source } from "@/lib/services/contract";
import type { AgentContractEvidence } from "@/lib/services/schemas";

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

export function brokenContracts(e: AgentContractEvidence) {
  return e.detail.contracts.filter((c) => c.violations > c.max);
}

/** Why the verdict is what it is, in the order `intelos agent check` decides it. */
export function verdictReason(e: AgentContractEvidence): string {
  if (e.stale) return `Stale: ${e.stale}. Run intelos agent check again.`;
  const broken = brokenContracts(e);
  if (broken.length) return `${plural(broken.length, "contract")} broken: more violating runs than allowed.`;
  const d = e.detail;
  if (d.errors > 0 && d.completed < d.min_trials) return `${plural(d.errors, "run")} errored, and ${d.completed} completed is fewer than the ${d.min_trials} required.`;
  if (d.errors > 0) return `No contract broken, but ${plural(d.errors, "run")} errored and were not observed to the end.`;
  if (d.completed < d.min_trials) return `No contract broken, but ${d.completed} completed run(s) is fewer than the ${d.min_trials} required.`;
  return `No contract broken across ${plural(d.completed, "completed run")}.`;
}

export function ContractEvidenceList({
  items, selected, onSelect, source, note,
}: {
  items: AgentContractEvidence[];
  selected: string | null;
  onSelect: (name: string) => void;
  source: Source;
  note?: string;
}) {
  const demo = source === "demo";
  return (
    <Panel
      flush
      id="contract-evidence"
      title="Contract evidence"
      description="The newest intelos agent check result for each agent. Recorded traces are checked against the contracts declared in intelos.toml; stale evidence (traces or config changed since) counts as inconclusive."
      actions={<SourceStamp source={source} note={note} />}
    >
      {items.length === 0 ? (
        <div className="p-4">
          <Empty title="No agent contract evidence recorded yet">
            Declare an agent and its contracts under <Mono className="text-xs">[[agents]]</Mono> in intelos.toml, record its runs as JSON lines, then run <Code>intelos agent check NAME --traces runs.jsonl</Code>. The result is recorded in the ledger as <Mono className="text-xs">agent_contract</Mono> and appears here.
          </Empty>
        </div>
      ) : (
        <ul className="divide-y divide-line" role="listbox" aria-label="Agents with contract evidence">
          {items.map((e) => {
            const name = e.detail.agent.name;
            const broken = brokenContracts(e);
            return (
              <li key={name}>
                <button
                  role="option"
                  aria-selected={name === selected}
                  onClick={() => onSelect(name)}
                  className={cn(
                    "grid w-full grid-cols-1 gap-2 px-4 py-3 text-left hover:bg-sunken/50 md:grid-cols-[minmax(0,1.3fr)_minmax(0,1fr)_minmax(0,1fr)_auto] md:items-center",
                    name === selected && "bg-sunken",
                  )}
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <VerdictBadge verdict={e.effective} size="sm" />
                      <span className="truncate font-medium text-ink">{name}</span>
                      {e.detail.agent.version && <Mono className="text-xs text-muted">{e.detail.agent.version}</Mono>}
                    </div>
                    {e.stale && <div className="mt-1 text-xs text-inconclusive">stale: {e.stale}</div>}
                  </div>
                  <div className="text-xs text-muted">
                    <span className="tabular-nums text-ink">{e.detail.contracts.length - broken.length}</span> of {plural(e.detail.contracts.length, "contract")} held
                  </div>
                  <div className="text-xs text-muted">
                    <span className="tabular-nums text-ink">{e.detail.completed}</span> completed of {e.detail.trials}
                    {e.detail.errors > 0 && <span> · {e.detail.errors} errored</span>}
                  </div>
                  <div className="text-xs text-muted md:text-right">{relFor(e.recorded_at, demo)}</div>
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </Panel>
  );
}

export function ContractEvidenceDetail({ e, source }: { e: AgentContractEvidence; source: Source }) {
  const d = e.detail;
  const demo = source === "demo";
  return (
    <Panel
      id="contract-detail"
      title={`agent:${d.agent.name}`}
      description={verdictReason(e)}
      actions={
        <>
          <EvidenceChip seq={e.seq} verdict={e.effective} />
          <SourceStamp source={source} />
        </>
      }
    >
      <div className="grid grid-cols-2 gap-4 md:grid-cols-4">
        <Figure label="Verdict" value={<VerdictBadge verdict={e.effective} />} sub={e.stale ? `recorded ${e.status}, now stale` : undefined} />
        <Figure label="Completed runs" value={d.completed} sub={`min_trials ${d.min_trials}`} />
        <Figure label="Errored runs" value={d.errors} sub={`of ${d.trials} recorded`} />
        <Figure label="Contracts broken" value={brokenContracts(e).length} sub={`of ${d.contracts.length}`} />
      </div>

      <div className="mt-5 overflow-x-auto">
        <table className="w-full min-w-[40rem] text-sm">
          <caption className="sr-only">Contracts for {d.agent.name} and observed violations</caption>
          <thead>
            <tr className="border-b border-line text-left text-xs text-muted">
              <th scope="col" className="py-2 pr-3 font-medium">Contract</th>
              <th scope="col" className="py-2 pr-3 font-medium">Requires</th>
              <th scope="col" className="py-2 pr-3 text-right font-medium">Violating runs</th>
              <th scope="col" className="py-2 font-medium">Runs</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-line">
            {d.contracts.map((c) => {
              const broken = c.violations > c.max;
              return (
                <tr key={c.id} data-testid={`contract-${c.id}`}>
                  <td className="py-2.5 pr-3 align-top">
                    <div className="flex items-center gap-2">
                      <VerdictBadge verdict={broken ? "fail" : "pass"} label={broken ? "Broken" : "Held"} size="sm" />
                      <Mono className="text-xs text-ink">{c.id}</Mono>
                    </div>
                    <Mono className="mt-1 block text-2xs text-muted">{c.kind}</Mono>
                  </td>
                  <td className="py-2.5 pr-3 align-top text-ink-2">{describeContract(c)}</td>
                  <td className={cn("py-2.5 pr-3 text-right align-top tabular-nums", broken ? "text-fail" : "text-ink")}>
                    {c.violations} <span className="text-xs text-muted">/ {c.max} allowed</span>
                  </td>
                  <td className="py-2.5 align-top">
                    {c.run_ids.length ? (
                      <div className="flex flex-wrap gap-1">
                        {c.run_ids.map((id) => <Mono key={id} className="rounded-[4px] border border-line px-1 text-2xs text-ink-2">{id}</Mono>)}
                        {c.violations > c.run_ids.length && <span className="text-2xs text-muted">+{c.violations - c.run_ids.length} more</span>}
                      </div>
                    ) : (
                      <span className="text-xs text-faint">—</span>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>

      <div className="mt-5 grid gap-5 lg:grid-cols-2">
        <div>
          <h3 className="text-xs font-semibold text-ink">What this does not show</h3>
          <ul className="mt-2 list-disc space-y-1 pl-4 text-sm text-muted">
            {d.limitations.map((l) => <li key={l}>{l}</li>)}
          </ul>
        </div>
        <dl className="grid grid-cols-1 gap-3 text-sm">
          <div>
            <dt className="text-xs text-muted">Traces</dt>
            <dd className="mt-0.5 truncate"><Mono className="text-xs text-ink">{d.traces.path}</Mono></dd>
            <dd className="text-xs text-muted">sha256 <Mono>{short(d.traces.sha256, 16)}</Mono></dd>
          </div>
          <div>
            <dt className="text-xs text-muted">Agent config</dt>
            <dd className="mt-0.5 truncate">{d.agent.config ? <Mono className="text-xs text-ink">{d.agent.config.path}</Mono> : <span className="text-xs text-faint">not declared</span>}</dd>
            {d.agent.config && <dd className="text-xs text-muted">sha256 <Mono>{short(d.agent.config.sha256, 16)}</Mono></dd>}
          </div>
          <div>
            <dt className="text-xs text-muted">Recorded</dt>
            <dd className="mt-0.5 text-xs text-ink-2">
              #{e.seq} · {relFor(e.recorded_at, demo)}
              {e.history > 1 && <> · {e.history - 1} earlier check{e.history > 2 ? "s" : ""}</>} ·{" "}
              <Link href="/ledger?kind=agent_contract" className="underline underline-offset-2 hover:text-ink">all agent_contract records</Link>
            </dd>
          </div>
        </dl>
      </div>
    </Panel>
  );
}
