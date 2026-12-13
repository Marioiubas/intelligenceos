"use client";
import { Lock } from "lucide-react";
import Link from "next/link";
import { useMemo, useState } from "react";
import { EvidenceChip } from "@/components/evidence/evidence-inspector";
import { PageHeader } from "@/components/shell/page-header";
import { columnHelper, DataTable } from "@/components/ui/data-table";
import { Field, Mono, Panel, Select, TabPanel, Tabs } from "@/components/ui/primitives";
import { QueryView } from "@/components/ui/query-view";
import { Caveat, SeverityBadge, SourceStamp } from "@/components/ui/status";
import { cn } from "@/lib/cn";
import { useStudio } from "@/lib/hooks/use-studio";
import type { AqFinding, AqPolicyEntry, AqPriority, AqStatus } from "@/lib/services/schemas";

const STATUS_WORD: Record<AqStatus, string> = {
  "classically-broken": "Broken today",
  "quantum-vulnerable": "Quantum-vulnerable",
  "reduced-margin": "Reduced margin",
  hybrid: "Hybrid",
  "quantum-resistant": "Quantum-resistant",
  unknown: "Unknown",
};
const PRIORITIES: AqPriority[] = ["critical", "high", "medium", "low", "info"];

const fh = columnHelper<AqFinding>();
const findingColumns = [
  fh.accessor((f) => f.assessment.priority, { id: "priority", header: "Priority", sortFn: (a: { original: AqFinding }, b: { original: AqFinding }) => PRIORITIES.indexOf(b.original.assessment.priority) - PRIORITIES.indexOf(a.original.assessment.priority), cell: (c) => <SeverityBadge severity={c.getValue()} /> }),
  fh.accessor((f) => f.algorithm?.name ?? f.asset_type, {
    id: "what",
    header: "Asset",
    cell: (c) => (
      <div>
        <span className="font-medium text-ink">{c.getValue()}</span>
        <div className="text-xs text-muted">
          {c.row.original.asset_type} · {c.row.original.usage}
        </div>
      </div>
    ),
  }),
  fh.accessor((f) => f.assessment.status, { id: "status", header: "Status", cell: (c) => <span className={cn("text-xs", c.getValue() === "classically-broken" ? "font-medium text-fail" : c.getValue() === "quantum-vulnerable" ? "text-inconclusive" : "text-ink-2")}>{STATUS_WORD[c.getValue()]}</span> }),
  fh.accessor((f) => f.location.path, { id: "where", header: "Where", cell: (c) => <Mono className="text-xs text-ink-2">{c.getValue()}{c.row.original.location.line ? `:${c.row.original.location.line}` : ""}</Mono> }),
  fh.accessor((f) => f.assessment.scope, { id: "scope", header: "Business scope", cell: (c) => <span className="text-xs text-muted">{c.getValue()}</span> }),
  fh.accessor((f) => f.assessment.score, { id: "score", header: "Rank", meta: { align: "right" }, cell: (c) => <span className="text-xs text-muted">{c.getValue()}</span> }),
];

const ph = columnHelper<AqPolicyEntry>();
const policyColumns = [
  ph.accessor("state", { header: "State", cell: (c) => <span className={cn("text-xs font-medium capitalize", c.getValue() === "violation" ? "text-fail" : c.getValue() === "pending" ? "text-inconclusive" : "text-muted")}>{c.getValue()}</span> }),
  ph.accessor("severity", { header: "Severity", cell: (c) => <SeverityBadge severity={c.getValue()} /> }),
  ph.accessor("rule_id", { header: "Rule", cell: (c) => <Mono className="text-xs">{c.getValue()}</Mono> }),
  ph.accessor("description", { header: "Requirement", cell: (c) => <span className="text-ink-2">{c.getValue()}</span> }),
  ph.accessor("deadline", { header: "Deadline", cell: (c) => <span className="text-xs text-muted">{c.getValue() ?? "now"}</span> }),
  ph.accessor("path", { header: "Asset", cell: (c) => <Mono className="text-xs text-muted">{c.getValue()}</Mono> }),
];

export default function Security() {
  const report = useStudio("aqReport");
  const probes = useStudio("aqProbes");
  const policy = useStudio("aqPolicy");
  const aqRecords = useStudio("ledger", { source: "aegisq", limit: 20 });
  const [priority, setPriority] = useState<string>("all");
  const findings = useMemo(() => (report.data?.data?.findings ?? []).filter((f) => priority === "all" || f.assessment.priority === priority), [report.data, priority]);

  return (
    <>
      <PageHeader
        engine="aegisq"
        title="Security"
        description="Where your systems use cryptography, which of it is broken today or exposed to a future quantum computer, and what to migrate first. AegisQ reads code, configuration, certificates and live endpoints offline and changes nothing."
        capabilities={["aq-inventory", "aq-probe", "aq-policy", "aq-gateway", "aq-ledger"]}
      >
        <Caveat className="mt-4">
          A starting inventory to verify, not an audit. Detectors miss things, so a clean scan does not prove that something is absent. Policy packs are UNREVIEWED and no independent human review of AegisQ is recorded.
        </Caveat>
      </PageHeader>

      <QueryView query={report} unavailableTitle="No AegisQ report connected">
        {(r, meta) => (
          <>
            <div className="mb-5 grid gap-5 lg:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_320px]">
              <Panel title={`Inventory of ${r.subject}`} actions={<SourceStamp source={meta.source} note={meta.note} />}>
                <div className="flex items-baseline gap-2">
                  <span className="text-2xl font-semibold tabular-nums">{r.summary.action_required}</span>
                  <span className="text-sm text-muted">of {r.summary.total} findings need action</span>
                </div>
                <div className="mt-4 space-y-1.5">
                  {PRIORITIES.map((p) => (
                    <div key={p} className="flex items-center gap-3">
                      <span className="w-16 text-xs capitalize text-muted">{p}</span>
                      <div className="h-2 flex-1 rounded-full bg-sunken">
                        <div className={cn("h-full rounded-full", p === "critical" || p === "high" ? "bg-fail" : p === "medium" ? "bg-inconclusive" : "bg-line-strong")} style={{ width: `${((r.summary.by_priority[p] ?? 0) / r.summary.total) * 100}%` }} />
                      </div>
                      <span className="w-6 text-right text-xs tabular-nums">{r.summary.by_priority[p] ?? 0}</span>
                    </div>
                  ))}
                </div>
              </Panel>
              <Panel title="By cryptographic status">
                <ul className="space-y-1.5 text-sm">
                  {Object.entries(r.summary.by_status)
                    .sort((a, b) => b[1] - a[1])
                    .map(([k, v]) => (
                      <li key={k} className="flex items-center justify-between">
                        <span className="text-ink-2">{STATUS_WORD[(k === "hybrid-pq" ? "hybrid" : k) as AqStatus] ?? k}</span>
                        <span className="tabular-nums text-muted">{v}</span>
                      </li>
                    ))}
                </ul>
              </Panel>
              <Panel title="Assumptions">
                <dl className="space-y-3">
                  <Field label="Data must stay secret for">{r.assumptions.data_lifetime_years} years</Field>
                  <Field label="Migration takes">{r.assumptions.migration_years} years</Field>
                  <Field label="Quantum arrival curve">{r.assumptions.crqc_cdf_is_illustrative_default ? <span className="text-inconclusive">Illustrative default</span> : "Set by you"}</Field>
                </dl>
                <div className="mt-3 flex flex-wrap gap-1">
                  {(aqRecords.data?.data ?? []).map((x) => (
                    <EvidenceChip key={x.seq} seq={x.seq} verdict={x.status} />
                  ))}
                </div>
              </Panel>
            </div>
            {r.warnings.map((w) => (
              <Caveat key={w} tone="warn" className="mb-5">
                {w}
              </Caveat>
            ))}
          </>
        )}
      </QueryView>

      <Tabs items={[{ value: "findings", label: "Findings" }, { value: "endpoints", label: "Endpoints" }, { value: "policy", label: "Migration policy" }, { value: "gated", label: "Gateway and audit" }]}>
        <TabPanel value="findings">
          <Panel
            flush
            title="Findings"
            description={report.data?.source === "demo" ? `The demo shows ${report.data.data?.findings.length} representative findings of the ${report.data.data?.summary.total} in the report.` : "Sorted by priority. The rank is AegisQ's ordering score, not a probability."}
            actions={
              <Select aria-label="Filter by priority" className="h-7 w-36 text-xs" value={priority} onChange={(e) => setPriority(e.target.value)}>
                <option value="all">All priorities</option>
                {PRIORITIES.map((p) => (
                  <option key={p} value={p}>
                    {p}
                  </option>
                ))}
              </Select>
            }
          >
            <QueryView query={report}>{() => <DataTable data={findings} columns={findingColumns} getRowId={(f) => f.fingerprint} />}</QueryView>
          </Panel>
          {findings[0] && (
            <p className="mt-3 text-xs text-muted">
              Each finding carries its evidence and a recommendation. Top item: <span className="text-ink-2">{findings[0].evidence}</span>. {findings[0].assessment.recommendation}
            </p>
          )}
        </TabPanel>
        <TabPanel value="endpoints">
          <Panel flush title="Key exchange on live endpoints" description="From an allow-listed probe. Certificates are recorded, not trust-validated." actions={<SourceStamp source={probes.data?.source} note={probes.data?.note} />}>
            <QueryView query={probes}>
              {(rows) => (
                <ul className="divide-y divide-line">
                  {rows.map((p) => {
                    const hybrid = p.negotiated_group?.includes("MLKEM") || p.negotiated_group?.includes("mlkem");
                    return (
                      <li key={p.target} className="grid gap-2 px-4 py-3 md:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_minmax(0,1.2fr)] md:items-center">
                        <div>
                          <Mono className="text-sm text-ink">{p.target}</Mono>
                          <div className="text-xs text-muted">{p.protocol ?? p.outcome}</div>
                        </div>
                        <div className="text-sm">
                          <span className={hybrid ? "text-ink" : "text-inconclusive"}>{p.negotiated_group ?? "—"}</span>
                          <div className="text-xs text-muted">{hybrid ? "Hybrid post-quantum key exchange negotiated" : "Classical key exchange only"}</div>
                        </div>
                        <div className="text-xs text-muted">
                          {p.certificate ? (
                            <>
                              {p.certificate.public_key} · {p.certificate.signature_algorithm} · expires {p.certificate.not_after}
                            </>
                          ) : (
                            p.notes.join(" ")
                          )}
                        </div>
                      </li>
                    );
                  })}
                </ul>
              )}
            </QueryView>
          </Panel>
        </TabPanel>
        <TabPanel value="policy">
          <Panel flush title={policy.data?.data?.pack ?? "Migration policy"} description="Deadlines from the selected policy pack, applied to this inventory. The pack itself has not been independently reviewed." actions={<SourceStamp source={policy.data?.source} note={policy.data?.note} />}>
            <QueryView query={policy}>{(p) => <DataTable data={p.entries} columns={policyColumns} />}</QueryView>
          </Panel>
        </TabPanel>
        <TabPanel value="gated">
          <div className="grid gap-5 md:grid-cols-2">
            {[
              { href: "/security/gateway", title: "Privacy gateway", text: "Egress control, data-loss prevention and pseudonymisation between your users and external models." },
              { href: "/security/audit", title: "Signed audit ledger", text: "A tamper-evident, independently verifiable record of every request that leaves your network." },
            ].map((x) => (
              <Link key={x.href} href={x.href} className="block rounded-panel border border-dashed border-line-strong p-4 hover:border-ink">
                <div className="flex items-center gap-2 text-sm font-medium text-ink">
                  <Lock size={14} className="text-fail" /> {x.title}
                </div>
                <p className="mt-1 text-sm text-muted">{x.text}</p>
                <p className="mt-2 text-xs text-fail">Review-gated design. Not operational.</p>
              </Link>
            ))}
          </div>
        </TabPanel>
      </Tabs>
    </>
  );
}
