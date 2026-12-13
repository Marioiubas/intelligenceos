"use client";
import { ArrowLeft } from "lucide-react";
import Link from "next/link";
import { useParams } from "next/navigation";
import { useState } from "react";
import { PageHeader } from "@/components/shell/page-header";
import { Code, Field, Mono, Panel } from "@/components/ui/primitives";
import { QueryView } from "@/components/ui/query-view";
import { SourceStamp, VerdictBadge } from "@/components/ui/status";
import { cn } from "@/lib/cn";
import { dur, relFor } from "@/lib/format";
import { useStudio } from "@/lib/hooks/use-studio";
import type { TaskStatus, TaskView } from "@/lib/services/schemas";

const CELL: Record<TaskStatus, string> = {
  Succeeded: "bg-pass/70 hover:bg-pass",
  Failed: "bg-fail hover:bg-fail",
  Running: "bg-ink-2 hover:bg-ink",
  Pending: "bg-sunken hover:bg-line border border-line",
  Cancelled: "bg-line-strong/60 hover:bg-line-strong",
};

export default function JobDetail() {
  const { id } = useParams<{ id: string }>();
  const q = useStudio("meshJob", Number(id));
  const [sel, setSel] = useState<TaskView | null>(null);

  return (
    <>
      <Link href="/infrastructure" className="mb-3 inline-flex items-center gap-1 text-xs text-muted hover:text-ink">
        <ArrowLeft size={12} /> Infrastructure
      </Link>
      <QueryView query={q} unavailableTitle="Job detail is not readable from the Studio yet">
        {({ job, tasks, truncated }, meta) => {
          const t = sel ?? tasks.find((x) => x.status === "Failed") ?? tasks[0];
          return (
            <>
              <PageHeader
                engine="computemesh"
                title={
                  <>
                    <span className="font-mono text-muted">{job.id}</span> {job.name}
                  </>
                }
                capabilities={["mesh-jobs"]}
                actions={
                  <>
                    <SourceStamp source={meta.source} note={meta.note} />
                    {job.finished ? <VerdictBadge verdict={job.failed || job.cancelled ? "fail" : "pass"} label={job.failed ? `${job.failed} failed` : job.cancelled ? "Cancelled" : "Succeeded"} /> : <VerdictBadge verdict="info" label="In progress" />}
                  </>
                }
              />
              <div className="grid gap-5 xl:grid-cols-3">
                <Panel title={`Tasks${truncated ? ` (first ${tasks.length} of ${job.total})` : ""}`} className="xl:col-span-2" description="Each cell is one task. Select one to see its last attempt.">
                  <div className="flex flex-wrap gap-1" role="listbox" aria-label="Tasks">
                    {tasks.map((x) => (
                      <button
                        key={x.slot}
                        role="option"
                        aria-selected={t?.slot === x.slot}
                        aria-label={`Task ${x.index}: ${x.status}`}
                        onClick={() => setSel(x)}
                        className={cn("size-4 rounded-[2px] transition-colors", CELL[x.status], t?.slot === x.slot && "ring-2 ring-focus ring-offset-1 ring-offset-surface")}
                      />
                    ))}
                  </div>
                  <div className="mt-4 flex flex-wrap gap-4 text-xs text-muted">
                    {(Object.keys(CELL) as TaskStatus[]).map((s) => (
                      <span key={s} className="inline-flex items-center gap-1.5">
                        <span className={cn("size-2.5 rounded-[2px]", CELL[s])} /> {s}
                      </span>
                    ))}
                  </div>
                  {job.blocked_reasons.length > 0 && <p className="mt-4 text-sm text-inconclusive">Blocked: {job.blocked_reasons.join("; ")}</p>}
                  {job.cancel_reason && <p className="mt-4 text-sm text-muted">Cancelled: {job.cancel_reason}</p>}
                </Panel>
                <Panel title="Job">
                  <dl className="space-y-3">
                    <Field label="Command template">
                      <Mono className="text-xs whitespace-normal break-all">{job.command ?? "—"}</Mono>
                    </Field>
                    <div className="grid grid-cols-2 gap-3">
                      <Field label="Elapsed">{dur(job.elapsed_ms)}</Field>
                      <Field label="Submitted">{job.submitted ? relFor(job.submitted, meta.source === "demo") : "—"}</Field>
                      <Field label="Durable">{job.durable ? "Survives a coordinator restart" : "No"}</Field>
                      <Field label="Depends on">{job.depends_on?.length ? job.depends_on.map((d) => <Link key={d} className="mr-1 hover:underline" href={`/infrastructure/jobs/${d}`}>job {d}</Link>) : "—"}</Field>
                    </div>
                  </dl>
                </Panel>
              </div>
              {t && (
                <Panel className="mt-5" title={`Task ${t.index}`} actions={<span className="text-xs text-muted">{t.status} · attempt {t.attempts}{t.worker ? ` · on ${t.worker}` : ""}</span>}>
                  {t.last ? (
                    <div className="grid gap-4 md:grid-cols-2">
                      <div>
                        <div className="mb-1 text-xs text-muted">stdout (tail) · exit {t.last.exit_code ?? "—"} · {dur(t.last.duration_ms)}</div>
                        <Code className="min-h-16">{t.last.stdout_tail || " "}</Code>
                      </div>
                      <div>
                        <div className="mb-1 text-xs text-muted">stderr (tail)</div>
                        <Code className={cn("min-h-16", t.last.stderr_tail && "text-fail")}>{t.last.stderr_tail || " "}</Code>
                      </div>
                    </div>
                  ) : (
                    <p className="text-sm text-muted">No finished attempt yet.</p>
                  )}
                </Panel>
              )}
            </>
          );
        }}
      </QueryView>
    </>
  );
}
