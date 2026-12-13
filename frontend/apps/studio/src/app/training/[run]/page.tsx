"use client";
import { ArrowLeft } from "lucide-react";
import Link from "next/link";
import { useParams } from "next/navigation";
import { ScalarChart } from "@/components/charts/scalar-chart";
import { PageHeader } from "@/components/shell/page-header";
import { Field, Mono, Panel } from "@/components/ui/primitives";
import { QueryView } from "@/components/ui/query-view";
import { SeverityBadge, SourceStamp, VerdictBadge } from "@/components/ui/status";
import { dur, num, relFor } from "@/lib/format";
import { useStudio } from "@/lib/hooks/use-studio";

export default function RunDetail() {
  const { run } = useParams<{ run: string }>();
  const id = decodeURIComponent(run);
  const q = useStudio("nsRun", id);

  return (
    <>
      <Link href="/training" className="mb-3 inline-flex items-center gap-1 text-xs text-muted hover:text-ink">
        <ArrowLeft size={12} /> Training
      </Link>
      <QueryView query={q}>
        {(r, meta) => {
          const markers = r.findings.filter((f) => f.step != null).map((f) => ({ step: f.step!, severity: f.severity, title: f.title }));
          const loss = [r.scalars.loss && { name: "train loss", ...r.scalars.loss }, r.scalars["eval/loss"] && { name: "eval loss", ...r.scalars["eval/loss"], dashed: true }].filter(Boolean) as { name: string; steps: number[]; values: number[]; dashed?: boolean }[];
          const verdict = r.status === "running" ? "inconclusive" : r.counts.error || r.counts.warning ? "fail" : "pass";
          return (
            <>
              <PageHeader
                engine="neuralsurgeon"
                title={r.name}
                description={`${r.model}, ${num(r.num_params)} parameters, ${r.optimizer}, ${r.profile} profile. ${r.status === "running" ? "Still running." : `Finished in ${dur(r.duration_s * 1000)}.`}`}
                capabilities={["ns-runs"]}
                actions={
                  <>
                    <SourceStamp source={meta.source} note={meta.note} />
                    <VerdictBadge verdict={verdict} label={r.status === "running" ? `Running · step ${r.steps}` : verdict === "pass" ? "No findings" : `${r.counts.error + r.counts.warning} findings`} />
                  </>
                }
              />
              <div className="grid gap-5 xl:grid-cols-3">
                <Panel title="Loss" className="xl:col-span-2" description={markers.length ? "Dashed verticals mark the step where a finding was raised." : undefined}>
                  {loss.length ? <ScalarChart series={loss} markers={markers} label={`Loss curve for ${r.name}`} height={240} /> : <p className="text-sm text-muted">This run recorded no loss scalar.</p>}
                </Panel>
                <Panel title="Run">
                  <dl className="grid grid-cols-2 gap-x-4 gap-y-3">
                    <Field label="Run id">
                      <Mono className="text-xs">{r.id}</Mono>
                    </Field>
                    <Field label="Started">{relFor(r.created, meta.source === "demo")}</Field>
                    <Field label="Steps">{num(r.steps)}</Field>
                    <Field label="Compared with">{r.parent ? <Link className="hover:underline" href={`/training/${encodeURIComponent(r.parent)}`}>{r.parent}</Link> : "—"}</Field>
                    {r.tune && (
                      <>
                        <Field label="Base model">
                          <Mono className="text-xs">{r.tune.base_id}</Mono>
                        </Field>
                        <Field label="Dataset">
                          <Mono className="text-xs">{r.tune.dataset_id}</Mono>
                        </Field>
                        <Field label="Training rows">{num(r.tune.train_rows)}</Field>
                        <Field label="Trainable params">{num(r.tune.trainable_params)}</Field>
                      </>
                    )}
                  </dl>
                </Panel>
              </div>

              <div className="mt-5 grid gap-5 xl:grid-cols-3">
                <Panel title="Findings" flush className="xl:col-span-2">
                  {r.findings.length === 0 ? (
                    <p className="px-4 py-4 text-sm text-muted">
                      No detector raised a finding. {r.profile === "light" && "The light profile samples less often, so short runs can hide slow-building problems."}
                    </p>
                  ) : (
                    <ul className="divide-y divide-line">
                      {r.findings.map((f) => (
                        <li key={f.id} className="px-4 py-4">
                          <div className="flex flex-wrap items-center gap-2">
                            <SeverityBadge severity={f.severity} />
                            <span className="text-sm font-medium text-ink">{f.title}</span>
                            <span className="ml-auto font-mono text-2xs text-muted">
                              {f.detector}
                              {f.step != null && ` · step ${f.step}`}
                              {f.location && ` · ${f.location}`}
                            </span>
                          </div>
                          <p className="mt-1.5 text-sm text-ink-2">{f.summary}</p>
                          {(f.causes.length > 0 || f.fixes.length > 0) && (
                            <div className="mt-2 grid gap-3 sm:grid-cols-2">
                              {f.causes.length > 0 && (
                                <div>
                                  <div className="text-xs font-medium text-muted">Likely causes</div>
                                  <ul className="mt-1 list-disc space-y-0.5 pl-4 text-sm text-ink-2">
                                    {f.causes.map((c) => (
                                      <li key={c}>{c}</li>
                                    ))}
                                  </ul>
                                </div>
                              )}
                              {f.fixes.length > 0 && (
                                <div>
                                  <div className="text-xs font-medium text-muted">Fixes</div>
                                  <ul className="mt-1 list-disc space-y-0.5 pl-4 text-sm text-ink-2">
                                    {f.fixes.map((c) => (
                                      <li key={c}>{c}</li>
                                    ))}
                                  </ul>
                                </div>
                              )}
                            </div>
                          )}
                        </li>
                      ))}
                    </ul>
                  )}
                </Panel>
                <Panel title="Gradient norm">
                  {r.scalars.grad_norm ? <ScalarChart series={[{ name: "grad norm", ...r.scalars.grad_norm }]} markers={markers} label={`Gradient norm for ${r.name}`} height={180} log={Math.max(...r.scalars.grad_norm.values) / Math.max(1e-9, Math.min(...r.scalars.grad_norm.values)) > 100} /> : <p className="text-sm text-muted">Not recorded.</p>}
                </Panel>
              </div>
            </>
          );
        }}
      </QueryView>
    </>
  );
}
