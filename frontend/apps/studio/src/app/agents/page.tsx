"use client";
import { useState } from "react";
import { ContractEvidenceDetail, ContractEvidenceList, verdictReason } from "@/components/agents/contract-evidence";
import { FlowCanvas, type FlowBox } from "@/components/charts/flow";
import { PageHeader } from "@/components/shell/page-header";
import { Mono, Panel } from "@/components/ui/primitives";
import { QueryView } from "@/components/ui/query-view";
import { Caveat, SourceStamp, VerdictBadge } from "@/components/ui/status";
import { cn } from "@/lib/cn";
import { num } from "@/lib/format";
import { useStudio } from "@/lib/hooks/use-studio";
import type { AgentContractEvidence, AgentDef } from "@/lib/services/schemas";

function graph(a: AgentDef) {
  const boxes: FlowBox[] = [
    { id: "in", label: "Request", sub: `class: ${a.data_class}`, x: 0, y: 120, tone: "muted" },
    { id: "agent", label: a.name, sub: `model: ${a.model_alias}`, x: 260, y: 120, tone: "strong" },
    ...a.knowledge.map((k, i) => ({ id: `k-${k}`, label: k, sub: "knowledge", x: 260, y: -40 - i * 80, tone: "muted" as const })),
    ...a.tools.map((t, i) => ({
      id: `t-${t.name}`,
      label: t.name,
      sub: `${t.kind}${t.approval === "human" ? " · needs a person" : ""}`,
      x: 540,
      y: i * 90 + 120 - ((a.tools.length - 1) * 90) / 2,
      tone: t.approval === "human" ? ("human" as const) : t.kind === "external" ? ("gate" as const) : ("default" as const),
    })),
  ];
  const links = [
    { from: "in", to: "agent" },
    ...a.knowledge.map((k) => ({ from: `k-${k}`, to: "agent", dashed: true })),
    ...a.tools.map((t) => ({ from: "agent", to: `t-${t.name}`, label: t.approval === "human" ? "approval" : undefined })),
  ];
  return { boxes, links };
}

function ContractEvidence() {
  const q = useStudio("agentContracts");
  const [sel, setSel] = useState<string | null>(null);
  return (
    <QueryView query={q} unavailableTitle="Agent contract evidence is not connected">
      {(items, meta) => {
        const e = items.find((x) => x.detail.agent.name === sel) ?? items[0];
        return (
          <div className="space-y-5">
            <ContractEvidenceList items={items} selected={e?.detail.agent.name ?? null} onSelect={setSel} source={meta.source} note={meta.note} />
            {e && <ContractEvidenceDetail e={e} source={meta.source} />}
          </div>
        );
      }}
    </QueryView>
  );
}

function ContractSummary({ name, evidence }: { name: string; evidence: AgentContractEvidence[] | null }) {
  const e = evidence?.find((x) => x.detail.agent.name === name);
  if (!e) {
    return (
      <>
        <div className="flex items-center gap-2">
          <VerdictBadge verdict="inconclusive" label="No evidence" />
          <Mono className="text-xs text-muted">agent:{name}</Mono>
        </div>
        <p className="mt-3 text-sm text-muted">
          No <Mono className="text-xs">agent_contract</Mono> record for this agent, so it cannot pass. Run <Mono className="text-xs">intelos agent check {name} --traces runs.jsonl</Mono> to record one.
        </p>
      </>
    );
  }
  return (
    <>
      <div className="flex items-center gap-2">
        <VerdictBadge verdict={e.effective} />
        <Mono className="text-xs text-muted">agent:{name}</Mono>
      </div>
      <p className="mt-3 text-sm text-muted">{verdictReason(e)}</p>
      <a href="#contract-evidence" className="mt-2 inline-block text-xs text-muted underline underline-offset-2 hover:text-ink">See the contract evidence above</a>
    </>
  );
}

export default function Agents() {
  const q = useStudio("agents");
  const evidence = useStudio("agentContracts");
  const [sel, setSel] = useState<string | null>(null);

  return (
    <>
      <PageHeader
        engine="intelos"
        title="Agents"
        description="An agent is a model with tools, knowledge and a contract: what it may read, what it may change, which actions need a person, and the tests its traces must pass before it is allowed to run."
        capabilities={["agent-contracts", "agents", "cp-agent"]}
      >
        <Caveat className="mt-4">
          Contract evidence is real in live mode: <Mono className="text-xs">intelos agent check</Mono> checks recorded agent runs against contracts and records the result in the ledger. There is no agent runtime yet, so the agent definitions and graphs below are design only.
        </Caveat>
      </PageHeader>
      <div className="mb-8">
        <ContractEvidence />
      </div>
      <h2 className="mb-3 text-sm font-semibold text-ink">Agent definitions <span className="font-normal text-muted">(design only)</span></h2>
      <QueryView query={q} unavailableTitle="Agent Studio is not built yet">
        {(agents, meta) => {
          const a = agents.find((x) => x.id === sel) ?? agents[0];
          const g = graph(a);
          return (
            <div className="grid gap-5 xl:grid-cols-[300px_minmax(0,1fr)]">
              <Panel flush title="Agents" actions={<SourceStamp source={meta.source} note={meta.note} />}>
                <ul className="divide-y divide-line" role="listbox" aria-label="Agents">
                  {agents.map((x) => (
                    <li key={x.id}>
                      <button role="option" aria-selected={x.id === a.id} onClick={() => setSel(x.id)} className={cn("w-full px-4 py-3 text-left hover:bg-sunken/50", x.id === a.id && "bg-sunken")}>
                        <div className="text-sm font-medium text-ink">{x.name}</div>
                        <div className="mt-0.5 text-xs text-muted">{x.purpose}</div>
                      </button>
                    </li>
                  ))}
                </ul>
              </Panel>
              <div className="space-y-5">
                <Panel title={a.name} description={a.purpose}>
                  <FlowCanvas boxes={g.boxes} links={g.links} ariaLabel={`${a.name}: uses ${a.model_alias}, reads ${a.knowledge.join(", ")}, may call ${a.tools.map((t) => t.name).join(", ")}`} />
                  <div className="mt-3 flex flex-wrap gap-4 text-xs text-muted">
                    <span className="inline-flex items-center gap-1.5"><span className="h-3 w-5 rounded-[2px] border border-dashed border-ink" /> needs a person to approve</span>
                    <span className="inline-flex items-center gap-1.5"><span className="h-3 w-5 rounded-[2px] border border-inconclusive" /> reaches outside your network</span>
                    <span className="inline-flex items-center gap-1.5"><span className="h-3 w-5 rounded-[2px] border border-dashed border-line-strong" /> context only</span>
                  </div>
                </Panel>
                <div className="grid gap-5 lg:grid-cols-2">
                  <Panel title="Contract">
                    <ContractSummary name={a.contract.id} evidence={evidence.data?.data ?? null} />
                  </Panel>
                  <Panel title="Data and volume">
                    <dl className="grid grid-cols-2 gap-4 text-sm">
                      <div>
                        <dt className="text-xs text-muted">Data class</dt>
                        <dd className="mt-1 text-ink">{a.data_class}</dd>
                      </div>
                      <div>
                        <dt className="text-xs text-muted">Runs, last 7 days</dt>
                        <dd className="mt-1 tabular-nums text-ink">{num(a.runs_7d)} <span className="text-xs text-faint">(illustrative)</span></dd>
                      </div>
                    </dl>
                  </Panel>
                </div>
              </div>
            </div>
          );
        }}
      </QueryView>
    </>
  );
}
