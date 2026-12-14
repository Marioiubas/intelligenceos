"use client";
import { Plus } from "lucide-react";
import Link from "next/link";
import { useRouter, useSearchParams } from "next/navigation";
import { Suspense, useMemo } from "react";
import { EvidenceChip } from "@/components/evidence/evidence-inspector";
import { DeploymentActions } from "@/components/models/deployment-actions";
import { RegisterModelDialog } from "@/components/models/register-model";
import { PageHeader } from "@/components/shell/page-header";
import { columnHelper, DataTable } from "@/components/ui/data-table";
import { Button, Mono, Panel, Tip } from "@/components/ui/primitives";
import { QueryView } from "@/components/ui/query-view";
import { LocationTag, SourceStamp, VerdictBadge } from "@/components/ui/status";
import { relFor, short } from "@/lib/format";
import { useDataSource } from "@/lib/data-source";
import { useStudio } from "@/lib/hooks/use-studio";
import type { ModelEntry } from "@/lib/services/schemas";

const h = columnHelper<ModelEntry>();
const columns = [
  h.accessor("name", {
    header: "Model",
    cell: (c) => (
      <div className="min-w-0">
        <Link href={`/models/${encodeURIComponent(c.getValue())}`} className="font-medium text-ink hover:underline" onClick={(e) => e.stopPropagation()}>
          {c.getValue()}
        </Link>
        <div className="truncate text-xs text-muted">{c.row.original.upstream ?? "—"}</div>
      </div>
    ),
  }),
  h.accessor("location", { header: "Runs on", cell: (c) => <LocationTag location={c.getValue()} provider={c.row.original.provider} /> }),
  h.accessor("weights_match", {
    header: "Weights",
    enableSorting: false,
    cell: (c) => {
      const m = c.row.original;
      if (!m.sha256) return <span className="text-xs text-faint">{m.location === "owned" ? "Not pinned" : "Provider-hosted"}</span>;
      if (m.weights_match === false) return <span className="text-xs font-medium text-fail">Pin mismatch</span>;
      return (
        <Tip content={m.weights_match ? "The file on disk matches the pinned sha256." : "Pinned, but the file has not been checked on this machine."}>
          <Mono className="text-xs text-ink-2">
            {short(m.sha256, 10)} {m.weights_match ? "✓" : "?"}
          </Mono>
        </Tip>
      );
    },
  }),
  h.display({
    id: "evals",
    header: "Task evidence",
    cell: (c) => (
      <div className="flex flex-wrap gap-1.5">
        {c.row.original.evaluations.map((e) =>
          e.seq != null && e.status ? (
            <span key={e.task} className="inline-flex items-center gap-1">
              <EvidenceChip seq={e.seq} verdict={e.stale ? "inconclusive" : e.status} />
              <span className="text-xs text-muted">{e.task}</span>
            </span>
          ) : (
            <span key={e.task} className="text-xs text-faint">
              {e.task}: no evaluation
            </span>
          ),
        )}
      </div>
    ),
  }),
  h.accessor("license", { header: "Licence", cell: (c) => <span className="text-xs text-muted">{c.getValue() ?? "—"}</span> }),
];

function ModelsInner() {
  const router = useRouter();
  const params = useSearchParams();
  const models = useStudio("models");
  const deployments = useStudio("deployments");
  const { source } = useDataSource();
  const registerOpen = params.get("register") === "1";
  const setRegister = (o: boolean) => router.replace(o ? "/models?register=1" : "/models", { scroll: false });
  const data = useMemo(() => models.data?.data ?? [], [models.data]);

  return (
    <>
      <PageHeader
        title="Models"
        description="Every model your workspace can route to, where it runs, the exact weights it is pinned to, and the evidence that it works for each task. A model serves a task only while its evaluation for that task passes."
        capabilities={["models", "register-model", "deployments", "deploy"]}
        actions={
          <Button variant="primary" onClick={() => setRegister(true)}>
            <Plus size={14} /> Register model
          </Button>
        }
      />

      <Panel title="Registry" actions={<SourceStamp source={models.data?.source} note={models.data?.note} />} flush>
        <QueryView query={models}>
          {() => <DataTable data={data} columns={columns} onRowClick={(m) => router.push(`/models/${encodeURIComponent(m.name)}`)} rowLabel={(m) => `Open ${m.name}`} getRowId={(m) => m.name} />}
        </QueryView>
      </Panel>

      <Panel
        className="mt-5"
        title="Deployments"
        description="An alias is a stable name your application calls. Deploying and rolling back are evidence-gated: they are refused unless the model's evaluation for the task passes and is current, and every change is recorded in the ledger. Promoting stays on the command line."
        actions={<SourceStamp source={deployments.data?.source} />}
        flush
      >
        <QueryView query={deployments}>
          {(d, meta) => (
            <>
              <div className="grid gap-0 md:grid-cols-2">
                <div className="border-b border-line md:border-r md:border-b-0">
                  <div className="px-4 pt-3 text-xs font-medium text-muted">Current</div>
                  <ul className="divide-y divide-line">
                    {Object.values(d.current).map((dep) => (
                      <li key={dep.alias} className="flex items-center gap-3 px-4 py-3">
                        <Mono className="w-20 shrink-0 text-sm text-ink">{dep.alias}</Mono>
                        <span className="text-faint">→</span>
                        <Link href={`/models/${encodeURIComponent(dep.model)}`} className="text-sm hover:underline">
                          {dep.model}
                        </Link>
                        <span className="text-xs text-muted">{dep.task}</span>
                        <EvidenceChip seq={dep.seq} className="ml-auto" />
                      </li>
                    ))}
                  </ul>
                </div>
                <div>
                  <div className="px-4 pt-3 text-xs font-medium text-muted">History</div>
                  <ul className="divide-y divide-line">
                    {d.history.map((r) => (
                      <li key={r.seq} className="flex items-center gap-3 px-4 py-3">
                        <EvidenceChip seq={r.seq} />
                        <span className="min-w-0 flex-1 truncate text-sm text-ink-2">{r.title}</span>
                        <span className="text-xs text-faint">{relFor(r.recorded_at, meta.source === "demo")}</span>
                      </li>
                    ))}
                  </ul>
                </div>
              </div>
              {meta.source === "live" && <DeploymentActions models={data} current={d.current} />}
            </>
          )}
        </QueryView>
        {source === "demo" && (
          <div className="border-t border-line px-4 py-3">
            <div className="text-xs text-muted">
              Deploy from the command line, which refuses unless the model&apos;s evaluation for the task passes and is current:
              <Mono className="ml-1 text-ink-2">intelos deploy orders --model llama-3.1-8b --task order-extraction</Mono>
            </div>
            <div className="mt-1 text-xs text-muted">Demonstration data: this Studio does not deploy anything in demo mode. In live mode, with the control API configured, you can deploy and roll back here.</div>
          </div>
        )}
      </Panel>

      <div className="mt-5 flex flex-wrap items-center gap-2 text-xs text-muted">
        <VerdictBadge verdict="pass" size="sm" /> passing and current
        <VerdictBadge verdict="inconclusive" size="sm" className="ml-2" /> stale or not enough samples
        <VerdictBadge verdict="fail" size="sm" className="ml-2" /> below the task&apos;s threshold
      </div>

      <RegisterModelDialog open={registerOpen} onOpenChange={setRegister} />
    </>
  );
}

export default function ModelsPage() {
  return (
    <Suspense>
      <ModelsInner />
    </Suspense>
  );
}
