"use client";
import { useRef, type ReactNode } from "react";
import { useEntrance } from "@/components/motion/motion";
import { CAPABILITIES, ENGINE_LABEL, ENGINE_VERSION, type Engine, type Maturity } from "@/lib/services/capabilities";
import { MaturityBadge } from "../ui/status";

const ORDER: Maturity[] = ["review-gated", "design-only", "experimental", "bridge", "live"];

/**
 * Every page states what it is and how real it is: the engine behind it and
 * the maturity of each capability it shows (from the capability register).
 */
export function PageHeader({
  title,
  description,
  engine,
  capabilities = [],
  actions,
  children,
}: {
  title: ReactNode;
  description?: ReactNode;
  engine?: Engine;
  capabilities?: string[];
  actions?: ReactNode;
  children?: ReactNode;
}) {
  const ref = useRef<HTMLElement>(null);
  useEntrance(ref, "rise");
  const caps = CAPABILITIES.filter((c) => capabilities.includes(c.id));
  const maturities = ORDER.filter((m) => caps.some((c) => c.maturity === m));
  return (
    <header ref={ref} data-enter="" className="mb-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="min-w-0">
          {engine && (
            <div className="mb-1 text-xs text-muted">
              {ENGINE_LABEL[engine]} <span className="font-mono text-faint">{ENGINE_VERSION[engine]}</span>
            </div>
          )}
          <h1 className="text-2xl font-semibold tracking-tight text-ink">{title}</h1>
          {description && <p className="mt-1.5 max-w-[68ch] text-sm leading-relaxed text-muted">{description}</p>}
        </div>
        {actions && <div className="flex shrink-0 flex-wrap items-center gap-2">{actions}</div>}
      </div>
      {maturities.length > 0 && (
        <div className="mt-3 flex flex-wrap items-center gap-1.5" aria-label="Capability maturity">
          {maturities.map((m) => (
            <MaturityBadge key={m} maturity={m} />
          ))}
          <span className="ml-1 text-xs text-faint">
            {caps.map((c) => c.label).slice(0, 4).join(", ")}
            {caps.length > 4 ? ` and ${caps.length - 4} more` : ""}
          </span>
        </div>
      )}
      {children}
    </header>
  );
}
