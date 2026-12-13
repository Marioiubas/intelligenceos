"use client";
import { Play } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { PageHeader } from "@/components/shell/page-header";
import { columnHelper, DataTable } from "@/components/ui/data-table";
import { Button, Mono, Panel, Tip } from "@/components/ui/primitives";
import { QueryView } from "@/components/ui/query-view";
import { Caveat, MaturityBadge, SourceStamp, VerdictBadge } from "@/components/ui/status";
import { useDataSource } from "@/lib/data-source";
import { num, relFor } from "@/lib/format";
import { useStudio } from "@/lib/hooks/use-studio";
import type { NsAdapter, NsRunSummary, Verdict } from "@/lib/services/schemas";

const runVerdict = (r: NsRunSummary): Verdict => (r.status === "running" ? "inconclusive" : r.counts.error > 0 ? "fail" : r.counts.warning > 0 ? "fail" : "pass");
const runWord = (r: NsRunSummary) => (r.status === "running" ? "Running" : r.counts.error > 0 ? "Errors" : r.counts.warning > 0 ? "Warnings" : "Clean");

function useRunColumns() {
  const { source } = useDataSource();
  const h = columnHelper<NsRunSummary>();
  return [
    h.accessor("name", {
      header: "Run",
      cell: (c) => (
        <div>
          <span className="font-medium text-ink">{c.getValue()}</span>
          <div className="font-mono text-2xs text-muted">{c.row.original.id}</div>
        </div>
      ),
    }),
    h.accessor("status", { header: "Result", cell: (c) => <VerdictBadge verdict={runVerdict(c.row.original)} label={runWord(c.row.original)} size="sm" /> }),
    h.accessor("steps", { header: "Steps", meta: { align: "right" }, cell: (c) => num(c.getValue()) }),
    h.display({
      id: "findings",
      header: "Findings",
      cell: (c) => {
        const k = c.row.original.counts;
        return (
          <span className="text-xs tabular-nums">
            <span className={k.error ? "text-fail" : "text-faint"}>{k.error} errors</span> · <span className={k.warning ? "text-inconclusive" : "text-faint"}>{k.warning} warnings</span> · <span className="text-faint">{k.info} info</span>
          </span>
        );
      },
    }),
    h.accessor("parent", { header: "Compared with", cell: (c) => (c.getValue() ? <Mono className="text-xs text-muted">{c.getValue()}</Mono> : <span className="text-faint">—</span>) }),
    h.accessor("created", { header: "Started", sortFn: "datetime", cell: (c) => <span className="text-xs text-muted">{relFor(c.getValue(), source === "demo")}</span> }),
  ];
}

const ah = columnHelper<NsAdapter>();
const adapterColumns = [
  ah.accessor("name", { header: "Adapter", cell: (c) => <span className="font-medium">{c.getValue()}@{c.row.original.version}</span> }),
  ah.accessor("task", { header: "Task", cell: (c) => <span className="text-muted">{c.getValue()}</span> }),
  ah.accessor("parent", { header: "From", cell: (c) => <Mono className="text-xs text-muted">{c.getValue() ?? "base"}</Mono> }),
  ah.display({
    id: "loss",
    header: "Eval loss (best @ step)",
    meta: { align: "right" },
    cell: (c) => (
      <span className="tabular-nums">
        {c.row.original.metrics.eval_loss.toFixed(3)} <span className="text-muted">({c.row.original.metrics.best_eval_loss.toFixed(3)} @ {c.row.original.metrics.best_eval_step})</span>
      </span>
    ),
  }),
  ah.accessor("trainable_params", { header: "Trainable", meta: { align: "right" }, cell: (c) => num(c.getValue()) }),
  ah.display({ id: "f", header: "Checks", cell: (c) => (c.row.original.findings.length ? <VerdictBadge verdict="fail" size="sm" label={`${c.row.original.findings.length} finding`} /> : <VerdictBadge verdict="pass" size="sm" label="Clean" />) }),
];

export default function Training() {
  const router = useRouter();
  const runs = useStudio("nsRuns");
  const adapters = useStudio("nsAdapters");
  const columns = useRunColumns();

  return (
    <>
      <PageHeader
        engine="neuralsurgeon"
        title="Training"
        description="Every training and fine-tuning run, checked by NeuralSurgeon's detectors while it runs: exploding gradients, masked labels, a model left in eval mode. A run with an error or warning fails its evidence until someone fixes it or waives the finding with a reason."
        capabilities={["ns-runs", "ns-adapters", "ns-submit", "ns-surgery"]}
        actions={
          <Tip content="Starting and cancelling fine-tunes waits for NeuralSurgeon's job API (T8). Today runs start with `intelos train` or `neuralsurgeon tune` on the training machine.">
            <span>
              <Button variant="primary" disabled>
                <Play size={14} /> Start fine-tune
              </Button>
            </span>
          </Tip>
        }
      />

      <Panel title="Runs" actions={<SourceStamp source={runs.data?.source} note={runs.data?.note} />} flush>
        <QueryView query={runs}>
          {(data) => <DataTable data={data} columns={columns} onRowClick={(r) => router.push(`/training/${encodeURIComponent(r.id)}`)} rowLabel={(r) => `Open run ${r.id}`} getRowId={(r) => r.id} />}
        </QueryView>
      </Panel>

      <div className="mt-5 grid gap-5 xl:grid-cols-3">
        <Panel title="Adapters" description="LoRA adapters and their lineage, from neuralsurgeon tune." actions={<SourceStamp source={adapters.data?.source} note={adapters.data?.note} />} flush className="xl:col-span-2">
          <QueryView query={adapters} unavailableTitle="Adapters are read through the CLI bridge">
            {(data) => <DataTable data={data} columns={adapterColumns} getRowId={(a) => a.id} />}
          </QueryView>
        </Panel>
        <Panel title="Start a fine-tune" actions={<MaturityBadge maturity="design-only" />}>
          <div className="space-y-3 text-sm text-ink-2">
            <p>Until the job API exists, start runs on the training machine. Intelligence OS records the lineage, data digest, contamination check and NeuralSurgeon verdict:</p>
            <pre className="scrollbar-thin overflow-x-auto rounded-control border border-line bg-sunken px-3 py-2 font-mono text-2xs">{`intelos train --task ticket-routing \\
  --base qwen-0.5b-tickets --as qwen-0.5b-tickets-v3 \\
  --data tickets-train.jsonl -- python finetune.py`}</pre>
            <Caveat>
              Live surgery on a running job exists in NeuralSurgeon but is experimental, so the Studio shows it read-only.
            </Caveat>
            <Link href="/models" className="text-xs text-muted underline-offset-2 hover:text-ink hover:underline">
              See trained models and their evaluations
            </Link>
          </div>
        </Panel>
      </div>
    </>
  );
}
