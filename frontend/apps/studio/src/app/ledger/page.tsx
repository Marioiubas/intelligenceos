"use client";
import { useMutation } from "@tanstack/react-query";
import { ShieldCheck } from "lucide-react";
import { useRouter, useSearchParams } from "next/navigation";
import { Suspense, useEffect, useMemo, useRef } from "react";
import { useEvidence } from "@/components/evidence/evidence-inspector";
import { PageHeader } from "@/components/shell/page-header";
import { Button, Code, Mono, Panel, Select } from "@/components/ui/primitives";
import { QueryView } from "@/components/ui/query-view";
import { Caveat, SourceStamp, VerdictGlyph } from "@/components/ui/status";
import { cn } from "@/lib/cn";
import { useDataSource } from "@/lib/data-source";
import { absTime, relFor, short } from "@/lib/format";
import { useStudio } from "@/lib/hooks/use-studio";
import type { LedgerQuery } from "@/lib/services/contract";

const SOURCES = ["intelos", "codeproof", "neuralsurgeon", "computemesh", "aegisq", "sandbox"];
const KINDS = ["model_evaluation", "deployment", "policy_approval", "verification_report", "training_run", "mesh_job", "crypto_inventory", "inference", "routing_decision", "sandbox_session", "sandbox_host"];
const STATUSES = ["pass", "fail", "inconclusive", "info"];

function Ledger() {
  const router = useRouter();
  const params = useSearchParams();
  const { api, source } = useDataSource();
  const { open } = useEvidence();
  const q: LedgerQuery = { limit: 500, source: params.get("source") ?? undefined, kind: params.get("kind") ?? undefined, status: params.get("status") ?? undefined };
  const ledger = useStudio("ledger", q);
  const verify = useMutation({ mutationKey: [source, "verify"], mutationFn: () => api.verify() });
  const asked = useRef(false);

  useEffect(() => {
    if (params.get("verify") === "1" && !asked.current) {
      asked.current = true;
      verify.mutate();
    }
  }, [params, verify]);

  const set = (k: string, v: string) => {
    const p = new URLSearchParams(params);
    if (v) p.set(k, v);
    else p.delete(k);
    p.delete("verify");
    router.replace(`/ledger${p.size ? `?${p}` : ""}`);
  };

  const rows = ledger.data?.data;
  const days = useMemo(() => {
    const groups = new Map<string, NonNullable<typeof rows>>();
    for (const r of rows ?? []) {
      const d = r.recorded_at.slice(0, 10);
      if (!groups.has(d)) groups.set(d, []);
      groups.get(d)!.push(r);
    }
    return [...groups.entries()];
  }, [rows]);

  const v = verify.data;

  return (
    <>
      <PageHeader
        engine="intelos"
        title="Evidence ledger"
        description="Every evaluation, deployment, policy approval, verification report, training run and mesh job, in the order it was recorded. Each record commits to the one before it, so a change anywhere breaks the chain from that point on."
        capabilities={["ledger"]}
        actions={
          <Button variant="secondary" onClick={() => verify.mutate()} disabled={verify.isPending}>
            <ShieldCheck size={14} /> {verify.isPending ? "Checking the chain…" : "Verify chain"}
          </Button>
        }
      />

      {v?.data && (
        <Caveat tone={v.data.ok ? "neutral" : "warn"} className="mb-5">
          {v.data.ok ? (
            <>
              <span className="font-medium">Chain intact.</span> Recomputed {v.data.records} records; head <Mono className="text-xs">{short(v.data.head ?? "", 16)}</Mono>.{" "}
              {v.source === "demo" && "Demonstration ledger: hashes are illustrative. In live mode this runs intelos verify on your workspace."}
            </>
          ) : (
            <>
              <span className="font-medium">Chain broken.</span> {v.data.error}
            </>
          )}
        </Caveat>
      )}
      {v && !v.data && <Caveat tone="warn" className="mb-5">{v.note}</Caveat>}

      <div className="mb-4 flex flex-wrap items-center gap-2">
        <Select aria-label="Engine" className="h-8 w-40 text-xs" value={q.source ?? ""} onChange={(e) => set("source", e.target.value)}>
          <option value="">All engines</option>
          {SOURCES.map((s) => (
            <option key={s} value={s}>
              {s}
            </option>
          ))}
        </Select>
        <Select aria-label="Kind" className="h-8 w-48 text-xs" value={q.kind ?? ""} onChange={(e) => set("kind", e.target.value)}>
          <option value="">All kinds</option>
          {KINDS.map((s) => (
            <option key={s} value={s}>
              {s.replace(/_/g, " ")}
            </option>
          ))}
        </Select>
        <Select aria-label="Verdict" className="h-8 w-36 text-xs" value={q.status ?? ""} onChange={(e) => set("status", e.target.value)}>
          <option value="">Any verdict</option>
          {STATUSES.map((s) => (
            <option key={s} value={s}>
              {s}
            </option>
          ))}
        </Select>
        <span className="ml-auto">
          <SourceStamp source={ledger.data?.source} note={ledger.data?.note} />
        </span>
      </div>

      <QueryView query={ledger}>
        {(rows, meta) =>
          rows.length === 0 ? (
            <Panel>
              <p className="text-sm text-muted">No records match these filters.</p>
            </Panel>
          ) : (
            <div className="space-y-5">
              {days.map(([day, recs]) => (
                <Panel key={day} flush title={<span className="font-mono text-xs text-muted">{day}</span>}>
                  <ol className="divide-y divide-line">
                    {recs.map((r) => (
                      <li key={r.seq}>
                        <button onClick={() => open(r.seq)} className="grid w-full grid-cols-[3.5rem_1rem_minmax(0,1fr)_auto] items-center gap-3 px-4 py-2.5 text-left hover:bg-sunken/50 md:grid-cols-[3.5rem_1rem_minmax(0,1fr)_12rem_10rem_6rem]">
                          <Mono className="text-xs text-muted">#{r.seq}</Mono>
                          <VerdictGlyph verdict={r.status} />
                          <span className="min-w-0 truncate text-sm text-ink">{r.title}</span>
                          <Mono className="hidden truncate text-xs text-muted md:block">{r.subject}</Mono>
                          <span className="hidden text-xs text-muted md:block">
                            {r.source} · {r.kind.replace(/_/g, " ")}
                          </span>
                          <span className={cn("text-right text-xs text-faint")} title={absTime(r.recorded_at)}>
                            {relFor(r.recorded_at, meta.source === "demo")}
                          </span>
                        </button>
                      </li>
                    ))}
                  </ol>
                </Panel>
              ))}
            </div>
          )
        }
      </QueryView>

      <Panel className="mt-5" title="Check it yourself" description="The Studio only reads the ledger. Verification is reproducible from the CLI on the machine that holds it.">
        <Code>{`intelos verify\nintelos log --source codeproof --status fail\nintelos show 12 --format json`}</Code>
      </Panel>
    </>
  );
}

export default function LedgerPage() {
  return (
    <Suspense>
      <Ledger />
    </Suspense>
  );
}
