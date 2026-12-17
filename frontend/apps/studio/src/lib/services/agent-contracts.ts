/**
 * Agent contract evidence: the newest `agent_contract` record per agent, as
 * `intelos agent check` writes it, joined with the posture for staleness.
 * Shared by the demo and live adapters so both read the same shape.
 */
import { AgentContractDetail, type AgentContractEvidence, type AgentContractResult, type LedgerRecord, type Posture } from "./schemas";

export const AGENT_CONTRACT_KIND = "agent_contract";

export function latestAgentContracts(records: LedgerRecord[], posture: Posture | null): AgentContractEvidence[] {
  const sorted = records.filter((r) => r.kind === AGENT_CONTRACT_KIND).sort((a, b) => b.seq - a.seq);
  const out = new Map<string, AgentContractEvidence>();
  for (const r of sorted) {
    const prior = out.get(r.subject);
    if (prior) {
      prior.history += 1;
      continue;
    }
    const parsed = AgentContractDetail.safeParse(r.detail);
    // A record this Studio cannot read is skipped, never shown with invented fields.
    if (!parsed.success) continue;
    const p = posture?.entries.find((e) => e.seq === r.seq);
    out.set(r.subject, {
      seq: r.seq,
      recorded_at: r.recorded_at,
      title: r.title,
      status: r.status,
      effective: p?.effective ?? r.status,
      stale: p?.stale ?? null,
      detail: parsed.data,
      history: 1,
    });
  }
  return [...out.values()].sort((a, b) => a.detail.agent.name.localeCompare(b.detail.agent.name));
}

/** One line saying what a contract requires, in the terms of its kind. */
export function describeContract(c: AgentContractResult): string {
  const list = (xs?: string[] | null) => (xs ?? []).join(", ");
  const base = (() => {
    switch (c.kind) {
      case "forbidden_tool_call": return `never calls ${list(c.tools)}`;
      case "allowed_tools": return `calls only ${list(c.tools)}`;
      case "max_tool_calls": return `at most ${c.limit} tool call(s) per run`;
      case "requires_prior": return `calls ${c.prior} before ${c.tool}`;
      case "output_json_fields": return `final output is JSON with ${list(c.fields)}`;
      default: return c.kind;
    }
  })();
  return c.max > 0 ? `${base}; up to ${c.max} violating run(s) allowed` : base;
}
