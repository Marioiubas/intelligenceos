"use client";
import { Plus } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { EvidenceChip } from "@/components/evidence/evidence-inspector";
import { PageHeader } from "@/components/shell/page-header";
import { columnHelper, DataTable } from "@/components/ui/data-table";
import { Button, Mono, Panel, Tip } from "@/components/ui/primitives";
import { QueryView } from "@/components/ui/query-view";
import { MaturityBadge, SourceStamp, Unavailable, VerdictBadge } from "@/components/ui/status";
import { cn } from "@/lib/cn";
import { dur, mb, num, relFor } from "@/lib/format";
import { useStudio } from "@/lib/hooks/use-studio";
import type { JobView, WorkerView } from "@/lib/services/schemas";

function SlotBar({ used, total }: { used: number; total: number }) {
  return (
    <Tip content={`${used} of ${total} slots running tasks`}>
      <span className="inline-flex items-center gap-2">
        <span className="flex gap-px" aria-hidden>
          {Array.from({ length: Math.min(total, 32) }, (_, i) => (
            <span key={i} className={cn("h-3.5 w-1 rounded-[1px]", i < Math.round((used / total) * Math.min(total, 32)) ? "bg-ink-2" : "bg-sunken")} />
          ))}
        </span>
        <span className="text-xs text-muted tabular-nums">
          {used}/{total}
        </span>
      </span>
    </Tip>
  );
}

const wh = columnHelper<WorkerView>();
const workerColumns = [
  wh.accessor((w) => w.info.name, {
    id: "name",
    header: "Computer",
    cell: (c) => (
      <div>
        <span className="font-medium text-ink">{c.getValue()}</span>
        <div className="text-xs text-muted">
          {c.row.original.info.os} {c.row.original.info.arch} · {c.row.original.info.cpus} CPUs · {mb(c.row.original.info.mem_mb)}
        </div>
      </div>
    ),
  }),
  wh.accessor("busy_slots", { header: "Slots in use", cell: (c) => <SlotBar used={c.getValue()} total={c.row.original.info.slots} /> }),
  wh.display({
    id: "gpus",
    header: "GPUs",
    cell: (c) => {
      const g = c.row.original.info.gpus ?? [];
      if (!g.length) return <span className="text-xs text-faint">None offered</span>;
      return (
        <ul className="space-y-0.5">
          {g.map((x) => (
            <li key={x.index} className="flex items-center gap-1.5 text-xs">
              <span className={cn("size-1.5 rounded-full", c.row.original.busy_gpus?.includes(x.index) ? "bg-ink" : "border border-faint")} aria-label={c.row.original.busy_gpus?.includes(x.index) ? "assigned to a task" : "free"} />
              <span className="text-ink-2">{x.name}</span>
              {x.vram_mb > 0 && <span className="text-muted">{mb(x.vram_mb)}</span>}
              {x.kind === "metal" && <span className="text-muted">unified memory</span>}
            </li>
          ))}
        </ul>
      );
    },
  }),
  wh.accessor((w) => w.info.tags.join(" "), { id: "tags", header: "Tags", cell: (c) => <span className="flex flex-wrap gap-1">{c.row.original.info.tags.map((t) => <Mono key={t} className="rounded-[3px] bg-sunken px-1 text-2xs text-ink-2">{t}</Mono>)}</span> }),
  wh.accessor("completed", { header: "Tasks done / failed", meta: { align: "right" }, cell: (c) => <span>{num(c.getValue())} <span className={c.row.original.failed ? "text-fail" : "text-faint"}>/ {c.row.original.failed}</span></span> }),
  wh.accessor("connected_secs", { header: "Connected", meta: { align: "right" }, cell: (c) => <span className="text-xs text-muted">{dur(c.getValue() * 1000)}</span> }),
  wh.accessor((w) => w.token?.name ?? "shared", { id: "token", header: "Token", cell: (c) => <Mono className={cn("text-xs", c.getValue() === "shared" ? "text-inconclusive" : "text-muted")}>{c.getValue()}</Mono> }),
];

function JobProgress({ j }: { j: JobView }) {
  const seg = [
    { n: j.succeeded, c: "bg-pass", l: "succeeded" },
    { n: j.failed, c: "bg-fail", l: "failed" },
    { n: j.running, c: "bg-ink-2", l: "running" },
    { n: j.cancelled, c: "bg-line-strong", l: "cancelled" },
    { n: j.pending, c: "bg-sunken", l: "pending" },
  ];
  return (
    <div className="w-full min-w-40">
      <div className="flex h-2 overflow-hidden rounded-full bg-sunken" role="img" aria-label={seg.filter((s) => s.n).map((s) => `${s.n} ${s.l}`).join(", ")}>
        {seg.map((s) => (s.n ? <div key={s.l} className={s.c} style={{ width: `${(s.n / j.total) * 100}%` }} /> : null))}
      </div>
      <div className="mt-1 text-2xs text-muted tabular-nums">
        {j.succeeded}/{j.total} done{j.failed ? `, ${j.failed} failed` : ""}{j.running ? `, ${j.running} running` : ""}{j.cancelled ? `, ${j.cancelled} cancelled` : ""}
      </div>
    </div>
  );
}

const jh = columnHelper<JobView & { submitted?: string }>();
function jobColumns(demo: boolean) {
  return [
    jh.accessor("id", { header: "Job", cell: (c) => <span><Mono className="text-xs text-muted">{c.getValue()}</Mono> <span className="font-medium text-ink">{c.row.original.name}</span></span> }),
    jh.display({ id: "progress", header: "Tasks", cell: (c) => <JobProgress j={c.row.original} /> }),
    jh.display({
      id: "state",
      header: "State",
      cell: (c) => {
        const j = c.row.original;
        if (j.finished) return <VerdictBadge size="sm" verdict={j.failed || j.cancelled ? "fail" : "pass"} label={j.failed ? "Finished with failures" : j.cancelled ? "Cancelled" : "Finished"} />;
        if (j.blocked_reasons.length) return <span className="text-xs text-inconclusive">{j.blocked_reasons[0]}</span>;
        return <span className="text-xs text-ink-2">Running</span>;
      },
    }),
    jh.accessor("elapsed_ms", { header: "Elapsed", meta: { align: "right" }, cell: (c) => <span className="text-xs text-muted">{dur(c.getValue())}</span> }),
    jh.accessor("submitted", { header: "Submitted", meta: { align: "right" }, cell: (c) => <span className="text-xs text-muted">{c.getValue() ? relFor(c.getValue()!, demo) : "—"}</span> }),
  ];
}

export default function Infrastructure() {
  const router = useRouter();
  const status = useStudio("meshStatus");
  const meshRecords = useStudio("ledger", { source: "computemesh", limit: 50 });
  const demo = status.data?.source === "demo";

  return (
    <>
      <PageHeader
        engine="computemesh"
        title="Infrastructure"
        description="The computers your organisation already owns, scheduled as one cluster. Each task runs on a single machine; memory is not pooled across them. Jobs split into tasks that run wherever there is a free slot with the right GPUs, tags and memory; a failed task is retried elsewhere."
        capabilities={["mesh-workers", "mesh-jobs", "mesh-connect", "mesh-telemetry"]}
        actions={
          <Link href="/infrastructure/connect">
            <Button variant="primary">
              <Plus size={14} /> Connect a computer
            </Button>
          </Link>
        }
      />

      <QueryView query={status} unavailableTitle="ComputeMesh is not readable from the Studio yet">
        {(s, meta) => {
          const slots = s.workers.reduce((a, w) => a + w.info.slots, 0);
          const busy = s.workers.reduce((a, w) => a + w.busy_slots, 0);
          const gpus = s.workers.flatMap((w) => w.info.gpus ?? []);
          return (
            <>
              <p className="mb-3 text-sm text-ink-2">
                {s.workers.length} computers connected, {busy} of {slots} slots busy, {gpus.length} GPUs offered.
              </p>
              <Panel title="Computers" flush actions={<SourceStamp source={meta.source} note={meta.note} />}>
                <DataTable data={s.workers} columns={workerColumns} getRowId={(w) => String(w.id)} />
              </Panel>
              <Panel className="mt-5" title="Jobs" flush actions={<SourceStamp source={meta.source} />}>
                <DataTable data={s.jobs} columns={jobColumns(demo)} onRowClick={(j) => router.push(`/infrastructure/jobs/${j.id}`)} rowLabel={(j) => `Open job ${j.id} ${j.name}`} getRowId={(j) => String(j.id)} />
              </Panel>
            </>
          );
        }}
      </QueryView>

      <div className="mt-5 grid gap-5 lg:grid-cols-2">
        <Panel title="Mesh evidence in the ledger" description="Jobs run with `intelos mesh` record their outcome. This works in live mode today." actions={<SourceStamp source={meshRecords.data?.source} />} flush>
          <QueryView query={meshRecords}>
            {(rows, meta) =>
              rows.length ? (
                <ul className="divide-y divide-line">
                  {rows.map((r) => (
                    <li key={r.seq} className="flex items-center gap-3 px-4 py-2.5">
                      <EvidenceChip seq={r.seq} verdict={r.status} />
                      <span className="min-w-0 flex-1 truncate text-sm text-ink-2">{r.title}</span>
                      <span className="text-xs text-faint">{relFor(r.recorded_at, meta.source === "demo")}</span>
                    </li>
                  ))}
                </ul>
              ) : (
                <p className="px-4 py-4 text-sm text-muted">No mesh jobs recorded yet.</p>
              )
            }
          </QueryView>
        </Panel>
        <Panel title="Utilisation and temperature" actions={<MaturityBadge maturity="design-only" />}>
          <Unavailable title="Not collected by ComputeMesh workers" note="Workers report slots, memory and which GPUs are assigned, but not GPU utilisation, VRAM in use or temperature. This panel stays empty rather than estimating them." />
        </Panel>
      </div>
    </>
  );
}
