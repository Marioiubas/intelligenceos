"use client";
import { ArrowLeft } from "lucide-react";
import Link from "next/link";
import { useParams } from "next/navigation";
import { EvidenceChip } from "@/components/evidence/evidence-inspector";
import { IntervalBar } from "@/components/evidence/interval-bar";
import { PageHeader } from "@/components/shell/page-header";
import { Code, Empty, Field, Mono, Panel } from "@/components/ui/primitives";
import { QueryView } from "@/components/ui/query-view";
import { LocationTag, SourceStamp, VerdictBadge } from "@/components/ui/status";
import { relFor, short, usd } from "@/lib/format";
import { useStudio } from "@/lib/hooks/use-studio";
import { readEvaluation } from "@/lib/services/evaluation";
import type { LedgerRecord, ModelEntry } from "@/lib/services/schemas";

function lineage(name: string, models: ModelEntry[]) {
  const chain: ModelEntry[] = [];
  let cur = models.find((m) => m.name === name);
  while (cur && chain.length < 8) {
    chain.unshift(cur);
    cur = cur.base ? models.find((m) => m.name === cur!.base) : undefined;
  }
  return chain;
}

export default function ModelDetail() {
  const { name: raw } = useParams<{ name: string }>();
  const name = decodeURIComponent(raw);
  const models = useStudio("models");
  const ledger = useStudio("ledger", { limit: 500 });
  const deployments = useStudio("deployments");

  return (
    <>
      <Link href="/models" className="mb-3 inline-flex items-center gap-1 text-xs text-muted hover:text-ink">
        <ArrowLeft size={12} /> Models
      </Link>
      <QueryView query={models}>
        {(all, meta) => {
          const m = all.find((x) => x.name === name);
          if (!m) return <Empty title={`No model named ${name}`}>It is not in this workspace&apos;s registry.</Empty>;
          const records: LedgerRecord[] = (ledger.data?.data ?? []).filter((r) => r.subject === name || r.subject.endsWith(`/${name}`));
          const evals = records.filter((r) => r.kind === "model_evaluation");
          const chain = lineage(name, all);
          const aliases = Object.values(deployments.data?.data?.current ?? {}).filter((d) => d.model === name);
          const demo = meta.source === "demo";
          return (
            <>
              <PageHeader
                title={<span className="font-mono">{m.name}</span>}
                description={m.upstream ? `Upstream ${m.upstream}${m.license ? `, licence ${m.license}` : ""}.` : undefined}
                capabilities={["models", "deployments"]}
                actions={<SourceStamp source={meta.source} note={meta.note} />}
              />
              <div className="grid gap-5 lg:grid-cols-3">
                <Panel title="Identity" className="lg:col-span-1">
                  <dl className="space-y-3">
                    <Field label="Runs on">
                      <LocationTag location={m.location} provider={m.provider} />
                    </Field>
                    <Field label="Pinned weights">
                      {m.sha256 ? <Mono className="text-xs">{short(m.sha256, 24)}…</Mono> : <span className="text-muted">{m.location === "owned" ? "Not pinned" : "Provider-hosted, cannot be pinned"}</span>}
                    </Field>
                    <Field label="File on disk">
                      {m.weights_match === true && <span className="text-pass">Matches the pin</span>}
                      {m.weights_match === false && <span className="text-fail">Does not match the pin. The gateway refuses this model.</span>}
                      {m.weights_match == null && <span className="text-muted">{m.weights ? "Not checked on this machine" : "—"}</span>}
                    </Field>
                    <Field label="Weights path">{m.weights ? <Mono className="text-xs">{m.weights}</Mono> : "—"}</Field>
                    <Field label="Serving as">
                      {aliases.length ? (
                        <span className="flex flex-wrap gap-2">
                          {aliases.map((a) => (
                            <span key={a.alias} className="inline-flex items-center gap-1">
                              <Mono>{a.alias}</Mono> <EvidenceChip seq={a.seq} />
                            </span>
                          ))}
                        </span>
                      ) : (
                        <span className="text-muted">No alias</span>
                      )}
                    </Field>
                  </dl>
                </Panel>

                <Panel title="Task evidence" description="Score with its 95% Wilson interval against the task's threshold. Pass: the lower bound clears the threshold with enough samples. Fail: the upper bound is below it. Anything between is inconclusive." className="lg:col-span-2">
                  {m.evaluations.length === 0 && <p className="text-sm text-muted">No tasks declared for this model.</p>}
                  <ul className="space-y-5">
                    {m.evaluations.map((e) => {
                      const rec = evals.find((r) => r.seq === e.seq);
                      const d = rec ? readEvaluation(rec.detail) : null;
                      return (
                        <li key={e.task}>
                          <div className="flex flex-wrap items-center gap-2">
                            <span className="text-sm font-medium text-ink">{e.task}</span>
                            {e.status ? <VerdictBadge verdict={e.stale ? "inconclusive" : e.status} size="sm" /> : <VerdictBadge verdict="info" size="sm" label="No evaluation" />}
                            {e.seq != null && <EvidenceChip seq={e.seq} />}
                            {d && (
                              <span className="ml-auto text-xs text-muted">
                                {d.metric} · n={d.n} · p50 {d.p50_latency_ms ?? "—"} ms · {usd(d.usd_per_request ?? null, 4)}/request
                              </span>
                            )}
                          </div>
                          {d ? (
                            <IntervalBar className="mt-2" score={d.score} low={d.low} high={d.high} threshold={d.min_score} verdict={e.status ?? "info"} />
                          ) : (
                            <p className="mt-1 text-xs text-muted">
                              Run <Mono>intelos eval --task {e.task} --model {m.name}</Mono> to produce evidence. Until then the gateway will not route this task here.
                            </p>
                          )}
                          {e.stale && <p className="mt-1 text-xs text-inconclusive">Stale: {e.stale}</p>}
                        </li>
                      );
                    })}
                  </ul>
                </Panel>
              </div>

              <div className="mt-5 grid gap-5 lg:grid-cols-3">
                <Panel title="Lineage" description="Base model, then each fine-tune, each with its training evidence." className="lg:col-span-1">
                  <ol className="relative space-y-3 border-l border-line pl-4">
                    {chain.map((c) => {
                      const train = (ledger.data?.data ?? []).find((r) => r.kind === "training_run" && r.source === "intelos" && r.subject === c.name);
                      return (
                        <li key={c.name} className="relative">
                          <span className="absolute top-1.5 -left-[21px] size-2.5 rounded-full border-2 border-surface bg-ink-2" aria-hidden />
                          <Link href={`/models/${encodeURIComponent(c.name)}`} className={c.name === name ? "font-mono text-sm font-medium" : "font-mono text-sm text-ink-2 hover:underline"}>
                            {c.name}
                          </Link>
                          {train && (
                            <div className="mt-1 flex items-center gap-1.5 text-xs text-muted">
                              <EvidenceChip seq={train.seq} verdict={train.status} /> trained {relFor(train.recorded_at, demo)}
                            </div>
                          )}
                        </li>
                      );
                    })}
                  </ol>
                </Panel>
                <Panel title="Evidence about this model" flush className="lg:col-span-2">
                  {records.length === 0 ? (
                    <p className="px-4 py-4 text-sm text-muted">No records name this model yet.</p>
                  ) : (
                    <ul className="divide-y divide-line">
                      {records.map((r) => (
                        <li key={r.seq} className="flex items-center gap-3 px-4 py-2.5">
                          <EvidenceChip seq={r.seq} verdict={r.status} />
                          <span className="min-w-0 flex-1 truncate text-sm text-ink-2">{r.title}</span>
                          <span className="shrink-0 text-xs text-faint">{relFor(r.recorded_at, demo)}</span>
                        </li>
                      ))}
                    </ul>
                  )}
                </Panel>
              </div>

              <Panel className="mt-5" title="Use it">
                <Code>{`curl $INTELOS_GATEWAY/v1/chat/completions \\
  -H "x-intelos-data-class: confidential" -H "x-intelos-task: ${m.evaluations[0]?.task ?? "<task>"}" \\
  -d '{"model": "${aliases[0]?.alias ?? m.name}", "messages": [{"role": "user", "content": "…"}]}'`}</Code>
              </Panel>
            </>
          );
        }}
      </QueryView>
    </>
  );
}
