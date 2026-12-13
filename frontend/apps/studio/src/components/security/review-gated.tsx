"use client";
import { Lock } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "@/lib/cn";
import { Panel } from "../ui/primitives";
import { Caveat, MaturityBadge } from "../ui/status";

export interface Gate {
  id: string;
  name: string;
  what: string;
  status: "not started" | "open findings" | "scheduled";
  findings?: string[];
}

/**
 * Frame for every review-gated surface (privacy gateway, signed audit
 * ledger, vault). It shows the design so customers can discuss it, and says
 * plainly that none of it is operational or a protection.
 */
export function ReviewGated({ capability, summary, gates, children }: { capability: string; summary: ReactNode; gates: Gate[]; children: ReactNode }) {
  return (
    <div className="space-y-5">
      <Caveat tone="gate">
        <span className="font-medium">Not operational, and not a protection.</span> {capability} exists as a design only. No code ships for it and no independent human review is recorded. Nothing on this page filters, encrypts, signs or stores anything. {summary}
      </Caveat>

      <div className="grid gap-5 xl:grid-cols-3">
        <div className="relative xl:col-span-2">
          <div className="pointer-events-none absolute top-3 right-3 z-10">
            <MaturityBadge maturity="review-gated" withHelp={false} />
          </div>
          {children}
        </div>
        <Panel title="What it is waiting for" description="Review gates that must close before this can be built or used.">
          <ol className="space-y-4">
            {gates.map((g) => (
              <li key={g.id} className="flex gap-3">
                <Lock size={14} className="mt-0.5 shrink-0 text-fail" aria-hidden />
                <div className="min-w-0">
                  <div className="text-sm font-medium text-ink">
                    <span className="font-mono text-xs text-muted">{g.id}</span> {g.name}
                  </div>
                  <p className="mt-0.5 text-sm text-muted">{g.what}</p>
                  <p className={cn("mt-1 text-xs", g.status === "open findings" ? "text-fail" : "text-muted")}>
                    {g.status === "open findings" ? `Open findings: ${g.findings?.join(", ")}` : g.status === "scheduled" ? "Scheduled" : "Not started"}
                  </p>
                </div>
              </li>
            ))}
          </ol>
        </Panel>
      </div>
    </div>
  );
}

/** A labelled box in a design diagram. Dashed borders say "designed, not built". */
export function DesignBox({ title, children, className }: { title: string; children?: ReactNode; className?: string }) {
  return (
    <div className={cn("rounded-control border border-dashed border-line-strong bg-paper px-3 py-2.5", className)}>
      <div className="text-sm font-medium text-ink">{title}</div>
      {children && <div className="mt-0.5 text-xs text-muted">{children}</div>}
    </div>
  );
}
