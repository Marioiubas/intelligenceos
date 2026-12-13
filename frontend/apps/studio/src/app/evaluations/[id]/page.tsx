"use client";
import { ArrowLeft } from "lucide-react";
import Link from "next/link";
import { useParams } from "next/navigation";
import { EvidenceChip } from "@/components/evidence/evidence-inspector";
import { PageHeader } from "@/components/shell/page-header";
import { columnHelper, DataTable } from "@/components/ui/data-table";
import { Empty, Field, Mono, Panel } from "@/components/ui/primitives";
import { QueryView } from "@/components/ui/query-view";
import { Caveat, SeverityBadge, SourceStamp, VerdictBadge } from "@/components/ui/status";
import { absTime } from "@/lib/format";
import { useStudio } from "@/lib/hooks/use-studio";
import type { CpFinding, CpRequirement, Verdict } from "@/lib/services/schemas";

const REQ_VERDICT: Record<CpRequirement["status"], Verdict> = { verified: "pass", failed: "fail", weak: "inconclusive", inconclusive: "inconclusive", not_tested: "fail", not_applicable: "info" };
const REQ_WORD: Record<CpRequirement["status"], string> = { verified: "Verified", failed: "Failed", weak: "Weak", inconclusive: "Inconclusive", not_tested: "Not tested", not_applicable: "Not applicable" };
const LEVELS: CpRequirement["evidence_level"][] = ["none", "traced", "tested", "confirmed"];

const rh = columnHelper<CpRequirement>();
const reqColumns = [
  rh.accessor("id", { header: "Requirement", cell: (c) => <Mono className="text-xs">{c.getValue()}</Mono> }),
  rh.accessor("title", { header: "Claim", cell: (c) => <span className="text-ink">{c.getValue()}</span> }),
  rh.accessor("criticality", { header: "Criticality", cell: (c) => <SeverityBadge severity={c.getValue()} /> }),
  rh.accessor("status", { header: "Status", cell: (c) => <VerdictBadge verdict={REQ_VERDICT[c.getValue()]} label={REQ_WORD[c.getValue()]} size="sm" /> }),
  rh.accessor("evidence_level", {
    header: "Evidence",
    cell: (c) => {
      const i = LEVELS.indexOf(c.getValue());
      return (
        <span className="inline-flex items-center gap-2" title={`Evidence level: ${c.getValue()}`}>
          <span className="flex gap-0.5" aria-hidden>
            {LEVELS.slice(1).map((_, j) => (
              <span key={j} className={j < i ? "h-2 w-3 rounded-[1px] bg-ink-2" : "h-2 w-3 rounded-[1px] bg-sunken"} />
            ))}
          </span>
          <span className="text-xs text-muted">{c.getValue()}</span>
        </span>
      );
    },
  }),
  rh.accessor("surviving_mutants", { header: "Mutants survived", meta: { align: "right" }, cell: (c) => <span className={c.getValue() ? "text-fail" : "text-muted"}>{c.getValue()}</span> }),
  rh.display({ id: "why", header: "Why", cell: (c) => <span className="text-xs text-muted">{c.row.original.reasons.join("; ") || (c.row.original.matched_tests.length ? `tests: ${c.row.original.matched_tests.join(", ")}` : "—")}</span> }),
];

const fh = columnHelper<CpFinding>();
const findingColumns = [
  fh.accessor("severity", { header: "Severity", cell: (c) => <SeverityBadge severity={c.getValue()} /> }),
  fh.accessor("rule", { header: "Rule", cell: (c) => <Mono className="text-xs">{c.getValue()}</Mono> }),
  fh.accessor("message", { header: "Finding", cell: (c) => <span className="text-ink">{c.getValue()}</span> }),
  fh.accessor("file", { header: "Location", cell: (c) => <Mono className="text-xs text-muted">{c.getValue()}:{c.row.original.line}</Mono> }),
  fh.accessor("confidence", { header: "Confidence", cell: (c) => <span className="text-xs text-muted">{c.getValue()}</span> }),
];

export default function ReportDetail() {
  const { id } = useParams<{ id: string }>();
  const reports = useStudio("cpReports");
  const ledger = useStudio("ledger", { source: "codeproof", limit: 200 });

  return (
    <>
      <Link href="/evaluations" className="mb-3 inline-flex items-center gap-1 text-xs text-muted hover:text-ink">
        <ArrowLeft size={12} /> Evaluations
      </Link>
      <QueryView query={reports}>
        {(all, meta) => {
          const r = all.find((x) => x.id === decodeURIComponent(id));
          if (!r) return <Empty title="Report not found" />;
          const rec = (ledger.data?.data ?? []).find((x) => x.subject === r.project_name);
          return (
            <>
              <PageHeader
                engine="codeproof"
                title={r.project_name}
                description={`VerificationReport ${r.schema_version} from CodeProof ${r.tool_version}, generated ${absTime(r.generated_at)}.`}
                capabilities={["cp-reports", "cp-signatures"]}
                actions={
                  <>
                    <SourceStamp source={meta.source} note={meta.note} />
                    {rec && <EvidenceChip seq={rec.seq} label="ledger" />}
                    <VerdictBadge verdict={r.verdict} />
                  </>
                }
              />
              <Panel>
                <dl className="grid grid-cols-2 gap-x-6 gap-y-4 md:grid-cols-4">
                  <Field label="Commit">
                    <Mono>{r.git_commit ?? "—"}</Mono>
                  </Field>
                  <Field label="Authenticity">{r.authenticity === "ed25519_signed_sha256" ? `Ed25519 signed · ${r.signature_key_id}` : "Unsigned · sha256 integrity only"}</Field>
                  <Field label="Tests ran">{r.execution_mode === "isolated" ? "In isolation" : r.execution_mode === "trusted_local" ? "Locally, trusted" : "Not run (static only)"}</Field>
                  <Field label="Mutation testing">{r.mutation ? `${r.mutation.killed} of ${r.mutation.tested} mutants killed` : "Not run"}</Field>
                  <Field label="Files scanned">{r.files_scanned}</Field>
                  <Field label="Tests found">{r.test_cases_found}</Field>
                  <Field label="Trust score (heuristic)">{r.trust_score}</Field>
                </dl>
              </Panel>
              <Panel className="mt-5" title="Requirements" description="Each claim, whether a test that can fail exercises it, and what survived mutation." flush>
                <DataTable data={r.requirements} columns={reqColumns} getRowId={(q) => q.id} />
              </Panel>
              <Panel className="mt-5" title="Findings" flush>
                <DataTable data={r.findings} columns={findingColumns} empty="No findings." />
              </Panel>
              {r.limitations.length > 0 && (
                <Caveat className="mt-5">
                  <span className="font-medium">Limitations stated by the report.</span> {r.limitations.join(" ")}
                </Caveat>
              )}
            </>
          );
        }}
      </QueryView>
    </>
  );
}
