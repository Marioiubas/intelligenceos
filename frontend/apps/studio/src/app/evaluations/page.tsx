"use client";
import Link from "next/link";
import { EvidenceChip } from "@/components/evidence/evidence-inspector";
import { IntervalBar } from "@/components/evidence/interval-bar";
import { PageHeader } from "@/components/shell/page-header";
import { Mono, Panel, TabPanel, Tabs, Tip } from "@/components/ui/primitives";
import { QueryView } from "@/components/ui/query-view";
import { SourceStamp, VerdictBadge } from "@/components/ui/status";
import { cn } from "@/lib/cn";
import { relFor } from "@/lib/format";
import { useStudio } from "@/lib/hooks/use-studio";
import { readEvaluation } from "@/lib/services/evaluation";

export default function Evaluations() {
  const reports = useStudio("cpReports");
  const ledger = useStudio("ledger", { limit: 500 });
  const posture = useStudio("posture");
  const records = ledger.data?.data ?? [];
  const modelEvals = records.filter((r) => r.kind === "model_evaluation");
  const demo = reports.data?.source === "demo";

  return (
    <>
      <PageHeader
        engine="codeproof"
        title="Evaluations"
        description="Evidence that software, models and agents do what they claim. CodeProof checks that each requirement is exercised by a test that can actually fail; Intelligence OS measures each model on each task with a confidence interval. Missing or stale evidence is never counted as a pass."
        capabilities={["cp-reports", "cp-signatures", "cp-agent"]}
      />
      <Tabs items={[{ value: "code", label: "Code verification", count: reports.data?.data?.length }, { value: "models", label: "Model evaluations", count: modelEvals.length }]}>
        <TabPanel value="code">
          <Panel flush title="Verification reports" actions={<SourceStamp source={reports.data?.source} note={reports.data?.note} />}>
            <QueryView query={reports}>
              {(data) => (
                <ul className="divide-y divide-line">
                  {data.map((r) => {
                    const verified = r.requirements.filter((q) => q.status === "verified").length;
                    const rec = records.find((x) => x.source === "codeproof" && x.subject === r.project_name);
                    const stale = rec && posture.data?.data?.entries.find((e) => e.seq === rec.seq)?.stale;
                    const shown = stale ? "inconclusive" : r.verdict;
                    return (
                      <li key={r.id} className="relative grid grid-cols-1 gap-3 px-4 py-4 hover:bg-sunken/50 md:grid-cols-[minmax(0,1.4fr)_minmax(0,1fr)_minmax(0,1fr)_auto] md:items-center">
                          <div className="min-w-0">
                            <div className="flex items-center gap-2">
                              <VerdictBadge verdict={shown} />
                              <Link href={`/evaluations/${encodeURIComponent(r.id)}`} className="font-medium text-ink after:absolute after:inset-0">
                                {r.project_name}
                              </Link>
                            </div>
                            <div className="mt-1 text-xs text-muted">
                              commit <Mono>{r.git_commit?.slice(0, 12) ?? "—"}</Mono> · {relFor(r.generated_at, demo)}
                              {stale && <span className="text-inconclusive"> · stale: {stale}</span>}
                            </div>
                          </div>
                          <div>
                            <div className="text-xs text-muted">Requirements verified</div>
                            <div className="mt-1 flex items-center gap-2">
                              <span className="text-sm tabular-nums">
                                {verified} of {r.requirements.length}
                              </span>
                              <span className="flex gap-px" aria-hidden>
                                {r.requirements.map((q) => (
                                  <span key={q.id} className={cn("h-3 w-1.5 rounded-[1px]", q.status === "verified" ? "bg-pass" : q.status === "failed" ? "bg-fail" : q.status === "weak" || q.status === "inconclusive" ? "bg-inconclusive" : "bg-line-strong")} />
                                ))}
                              </span>
                            </div>
                          </div>
                          <div>
                            <div className="text-xs text-muted">Report authenticity</div>
                            <div className="mt-1 text-sm">{r.authenticity === "ed25519_signed_sha256" ? <span>Signed, key <Mono className="text-xs">{r.signature_key_id?.slice(0, 8)}</Mono></span> : <span className="text-inconclusive">Unsigned, integrity only</span>}</div>
                          </div>
                          <div className="flex items-center gap-2 md:justify-end">
                            <span className="text-xs text-muted tabular-nums">{r.findings.length} findings</span>
                            {rec && <span className="relative z-10"><EvidenceChip seq={rec.seq} /></span>}
                          </div>
                      </li>
                    );
                  })}
                </ul>
              )}
            </QueryView>
          </Panel>
          <p className="mt-3 text-xs text-muted">
            CodeProof&apos;s trust score is a heuristic for sorting, not a probability. The verdict comes from requirement statuses and findings.
          </p>
        </TabPanel>
        <TabPanel value="models">
          <Panel flush title="Task evaluations" actions={<SourceStamp source={ledger.data?.source} />}>
            <QueryView query={ledger}>
              {() => (
                <ul className="divide-y divide-line">
                  {modelEvals.map((r) => {
                    const d = readEvaluation(r.detail);
                    const [task, model] = r.subject.split("/");
                    return (
                      <li key={r.seq} className="grid gap-4 px-4 py-4 md:grid-cols-[minmax(0,1fr)_minmax(0,1.3fr)] md:items-center">
                        <div className="min-w-0">
                          <div className="flex items-center gap-2">
                            <VerdictBadge verdict={r.status} size="sm" />
                            <Link href={`/models/${encodeURIComponent(model ?? "")}`} className="font-mono text-sm text-ink hover:underline">
                              {model}
                            </Link>
                            <span className="text-sm text-muted">on {task}</span>
                          </div>
                          <div className="mt-1 flex items-center gap-2 text-xs text-muted">
                            <EvidenceChip seq={r.seq} />
                            {d && (
                              <Tip content="Items in the held-out set the score was measured on.">
                                <span>
                                  {d.metric} · n={d.n}
                                </span>
                              </Tip>
                            )}
                            <span>{relFor(r.recorded_at, ledger.data?.source === "demo")}</span>
                          </div>
                        </div>
                        {d ? <IntervalBar score={d.score} low={d.low} high={d.high} threshold={d.min_score} verdict={r.status} /> : <span className="text-xs text-muted">No measurements in this record.</span>}
                      </li>
                    );
                  })}
                </ul>
              )}
            </QueryView>
          </Panel>
        </TabPanel>
      </Tabs>
    </>
  );
}
