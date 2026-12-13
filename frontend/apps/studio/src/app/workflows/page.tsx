"use client";
import { FlowCanvas, type FlowBox } from "@/components/charts/flow";
import { PageHeader } from "@/components/shell/page-header";
import { Panel } from "@/components/ui/primitives";
import { QueryView } from "@/components/ui/query-view";
import { Caveat, SourceStamp } from "@/components/ui/status";
import { useStudio } from "@/lib/hooks/use-studio";
import type { WorkflowDef } from "@/lib/services/schemas";

const KIND_LABEL: Record<WorkflowDef["steps"][number]["kind"], string> = { trigger: "Trigger", model: "Model", agent: "Agent", gate: "Rule", human: "Person", action: "Action" };

/** Longest-path layering: each step sits one column right of its furthest predecessor. */
function layout(w: WorkflowDef): FlowBox[] {
  const depth = new Map<string, number>(w.steps.map((s) => [s.id, 0]));
  for (let i = 0; i < w.steps.length; i++) for (const [a, b] of w.edges) depth.set(b, Math.max(depth.get(b)!, depth.get(a)! + 1));
  const rows = new Map<number, number>();
  return w.steps.map((s) => {
    const d = depth.get(s.id)!;
    const r = rows.get(d) ?? 0;
    rows.set(d, r + 1);
    return {
      id: s.id,
      label: s.label,
      sub: `${KIND_LABEL[s.kind]}${s.ref ? `: ${s.ref}` : ""}`,
      x: d * 240,
      y: r * 110,
      tone: s.kind === "gate" ? "gate" : s.kind === "human" ? "human" : s.kind === "trigger" ? "muted" : s.kind === "agent" || s.kind === "model" ? "strong" : "default",
    };
  });
}

export default function Workflows() {
  const q = useStudio("workflows");
  return (
    <>
      <PageHeader
        engine="intelos"
        title="Workflows"
        description="Chains of models, agents, rules and people that run when something happens. Each model and agent step is bound to the same evaluation and routing rules as a single request."
        capabilities={["workflows"]}
      >
        <Caveat className="mt-4">Design only. There is no workflow runtime, so nothing here runs or has run. The workflow below is demonstration data.</Caveat>
      </PageHeader>
      <QueryView query={q} unavailableTitle="The Workflow Engine is not built yet">
        {(wfs, meta) => (
          <div className="space-y-5">
            {wfs.map((w) => (
              <Panel key={w.id} title={w.name} description={`Starts when: ${w.trigger}`} actions={<SourceStamp source={meta.source} note={meta.note} />}>
                <FlowCanvas boxes={layout(w)} links={w.edges.map(([from, to]) => ({ from, to }))} height={300} ariaLabel={`${w.name}: ${w.steps.map((s) => s.label).join(", then ")}`} />
              </Panel>
            ))}
          </div>
        )}
      </QueryView>
    </>
  );
}

