"use client";
import "@xyflow/react/dist/base.css";
import { Background, BackgroundVariant, Handle, MarkerType, Position, ReactFlow, type Edge, type Node, type NodeProps } from "@xyflow/react";
import { useMemo, type ReactNode } from "react";
import { cn } from "@/lib/cn";

export interface FlowBox {
  id: string;
  label: ReactNode;
  sub?: ReactNode;
  /** Visual role. "gate" and "human" are the places where a person or a rule can stop the flow. */
  tone?: "default" | "strong" | "gate" | "human" | "muted";
  x: number;
  y: number;
}

type BoxData = { label: ReactNode; sub?: ReactNode; tone: NonNullable<FlowBox["tone"]> };

function Box({ data }: NodeProps<Node<BoxData>>) {
  return (
    <div
      className={cn(
        "w-[190px] rounded-control border bg-raised px-3 py-2 text-left shadow-none",
        data.tone === "strong" && "border-ink",
        data.tone === "default" && "border-line-strong",
        data.tone === "muted" && "border-dashed border-line-strong bg-paper",
        data.tone === "gate" && "border-inconclusive",
        data.tone === "human" && "border-ink border-dashed",
      )}
    >
      <Handle type="target" position={Position.Left} className="!size-1.5 !min-w-0 !border-0 !bg-faint" />
      <div className="text-sm font-medium text-ink">{data.label}</div>
      {data.sub && <div className="mt-0.5 text-xs text-muted">{data.sub}</div>}
      <Handle type="source" position={Position.Right} className="!size-1.5 !min-w-0 !border-0 !bg-faint" />
    </div>
  );
}

const nodeTypes = { box: Box };

/** A read-only diagram: nodes can be panned and zoomed, not edited or connected. */
export function FlowCanvas({ boxes, links, height = 360, ariaLabel }: { boxes: FlowBox[]; links: { from: string; to: string; label?: string; dashed?: boolean }[]; height?: number; ariaLabel: string }) {
  const nodes: Node<BoxData>[] = useMemo(
    () => boxes.map((b) => ({ id: b.id, type: "box", position: { x: b.x, y: b.y }, data: { label: b.label, sub: b.sub, tone: b.tone ?? "default" }, draggable: false, connectable: false, selectable: false })),
    [boxes],
  );
  const edges: Edge[] = useMemo(
    () =>
      links.map((l) => ({
        id: `${l.from}-${l.to}`,
        source: l.from,
        target: l.to,
        label: l.label,
        type: "smoothstep",
        markerEnd: { type: MarkerType.ArrowClosed, width: 14, height: 14, color: "var(--faint)" },
        style: { stroke: "var(--faint)", strokeWidth: 1.2, strokeDasharray: l.dashed ? "4 3" : undefined },
        labelStyle: { fill: "var(--muted)", fontSize: 11 },
        labelBgStyle: { fill: "var(--surface)" },
      })),
    [links],
  );
  return (
    <div style={{ height }} className="overflow-hidden rounded-control border border-line bg-paper" role="img" aria-label={ariaLabel}>
      <ReactFlow nodes={nodes} edges={edges} nodeTypes={nodeTypes} fitView fitViewOptions={{ padding: 0.15 }} nodesDraggable={false} nodesConnectable={false} elementsSelectable={false} proOptions={{ hideAttribution: true }} minZoom={0.4} maxZoom={1.5}>
        <Background variant={BackgroundVariant.Dots} gap={16} size={1} color="var(--line)" />
      </ReactFlow>
    </div>
  );
}
