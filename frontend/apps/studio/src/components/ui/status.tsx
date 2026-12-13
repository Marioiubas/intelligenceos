"use client";
import { AlertTriangle, CircleDashed, FlaskConical, Lock, Plug, Radio, ShieldAlert } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "@/lib/cn";
import { MATURITY_HELP, MATURITY_LABEL, type Maturity } from "@/lib/services/capabilities";
import type { Source } from "@/lib/services/contract";
import type { Location, Verdict } from "@/lib/services/schemas";
import { Tip } from "./primitives";

/* ───────────── Verdicts: the only saturated colour in the product ───────────── */

const VERDICT_STYLE: Record<Verdict, string> = {
  pass: "text-pass bg-pass-wash",
  fail: "text-fail bg-fail-wash",
  inconclusive: "text-inconclusive bg-inconclusive-wash",
  info: "text-info bg-info-wash",
};
const VERDICT_WORD: Record<Verdict, string> = { pass: "Pass", fail: "Fail", inconclusive: "Inconclusive", info: "Info" };

/** Shape carries the verdict too, so it reads without colour. */
export function VerdictGlyph({ verdict, className }: { verdict: Verdict; className?: string }) {
  const c = cn("shrink-0", className);
  if (verdict === "pass")
    return (
      <svg viewBox="0 0 12 12" width="12" height="12" className={c} aria-hidden>
        <circle cx="6" cy="6" r="5.25" fill="currentColor" />
        <path d="M3.6 6.2 5.2 7.7 8.4 4.5" stroke="var(--surface)" strokeWidth="1.5" fill="none" strokeLinecap="round" strokeLinejoin="round" />
      </svg>
    );
  if (verdict === "fail")
    return (
      <svg viewBox="0 0 12 12" width="12" height="12" className={c} aria-hidden>
        <rect x="0.75" y="0.75" width="10.5" height="10.5" rx="2" fill="currentColor" />
        <path d="M4 4l4 4M8 4 4 8" stroke="var(--surface)" strokeWidth="1.5" strokeLinecap="round" />
      </svg>
    );
  if (verdict === "inconclusive")
    return (
      <svg viewBox="0 0 12 12" width="12" height="12" className={c} aria-hidden>
        <path d="M6 .9 11.2 10.4H.8Z" fill="currentColor" strokeLinejoin="round" />
        <path d="M6 4.5v2.6" stroke="var(--surface)" strokeWidth="1.4" strokeLinecap="round" />
        <circle cx="6" cy="8.7" r=".8" fill="var(--surface)" />
      </svg>
    );
  return (
    <svg viewBox="0 0 12 12" width="12" height="12" className={c} aria-hidden>
      <circle cx="6" cy="6" r="4.6" stroke="currentColor" strokeWidth="1.5" fill="none" />
    </svg>
  );
}

export function VerdictBadge({ verdict, label, className, size = "md" }: { verdict: Verdict; label?: ReactNode; className?: string; size?: "sm" | "md" }) {
  return (
    <span className={cn("inline-flex items-center gap-1.5 rounded-full font-medium whitespace-nowrap", size === "sm" ? "h-5 px-1.5 text-2xs" : "h-6 px-2 text-xs", VERDICT_STYLE[verdict], className)}>
      <VerdictGlyph verdict={verdict} />
      {label ?? VERDICT_WORD[verdict]}
    </span>
  );
}

export const verdictText = (v: Verdict) => ({ pass: "text-pass", fail: "text-fail", inconclusive: "text-inconclusive", info: "text-info" })[v];

/* ───────────── Severity (CodeProof, AegisQ, NeuralSurgeon) ───────────── */

type Sev = "critical" | "high" | "medium" | "low" | "info" | "error" | "warning";
const SEV_VERDICT: Record<Sev, Verdict> = { critical: "fail", error: "fail", high: "fail", medium: "inconclusive", warning: "inconclusive", low: "info", info: "info" };

export function SeverityBadge({ severity, className }: { severity: Sev; className?: string }) {
  const strong = severity === "critical" || severity === "error";
  return (
    <span
      className={cn(
        "inline-flex h-5 items-center rounded-[4px] px-1.5 text-2xs font-medium capitalize",
        strong ? (severity === "critical" ? "bg-fail text-surface" : "bg-fail-wash text-fail") : VERDICT_STYLE[SEV_VERDICT[severity]],
        className,
      )}
    >
      {severity}
    </span>
  );
}

/* ───────────── Location: pattern, not colour ───────────── */

const LOC_WORD: Record<Location, string> = { owned: "Owned", confidential: "Confidential", external: "External" };
const LOC_HELP: Record<Location, string> = {
  owned: "Runs on hardware you control.",
  confidential: "Runs in a provider's confidential-computing environment.",
  external: "Runs on a third-party API outside your control.",
};

export function LocationGlyph({ location, size = 10, className }: { location: Location; size?: number; className?: string }) {
  return (
    <span
      aria-hidden
      className={cn("inline-block shrink-0 rounded-[2px] text-ink-2", location === "owned" && "bg-current", location === "confidential" && "hatch border border-current", location === "external" && "border-[1.5px] border-current", className)}
      style={{ width: size, height: size }}
    />
  );
}

export function LocationTag({ location, provider, className }: { location: Location; provider?: string; className?: string }) {
  return (
    <Tip content={LOC_HELP[location]}>
      <span className={cn("inline-flex items-center gap-1.5 text-xs text-ink-2", className)}>
        <LocationGlyph location={location} />
        {LOC_WORD[location]}
        {provider && <span className="text-muted">· {provider}</span>}
      </span>
    </Tip>
  );
}

/* ───────────── Maturity ───────────── */

const MAT_ICON: Record<Maturity, ReactNode> = {
  live: <Radio size={12} />,
  bridge: <Plug size={12} />,
  experimental: <FlaskConical size={12} />,
  "design-only": <CircleDashed size={12} />,
  "review-gated": <Lock size={12} />,
};

export function MaturityBadge({ maturity, className, withHelp = true }: { maturity: Maturity; className?: string; withHelp?: boolean }) {
  const el = (
    <span
      className={cn(
        "inline-flex h-6 items-center gap-1.5 rounded-control border px-2 text-xs font-medium whitespace-nowrap",
        maturity === "live" && "border-line text-ink-2",
        maturity === "bridge" && "border-line text-ink-2",
        maturity === "experimental" && "border-inconclusive/40 text-inconclusive",
        maturity === "design-only" && "border-dashed border-line-strong text-muted",
        maturity === "review-gated" && "border-fail/40 bg-fail-wash text-fail",
        className,
      )}
    >
      {MAT_ICON[maturity]}
      {MATURITY_LABEL[maturity]}
    </span>
  );
  return withHelp ? <Tip content={MATURITY_HELP[maturity]}>{el}</Tip> : el;
}

/* ───────────── Provenance ───────────── */

/** Stamped on every panel that renders synthetic data. */
export function DemoStamp({ className }: { className?: string }) {
  return (
    <Tip content="Synthetic demonstration data. Switch to Live in the top bar to read your own workspace.">
      <span className={cn("inline-flex h-5 items-center gap-1 rounded-[4px] border border-dashed border-line-strong px-1.5 text-2xs font-medium text-muted", className)}>
        Demo data
      </span>
    </Tip>
  );
}

export function SourceStamp({ source, note, className }: { source?: Source; note?: string; className?: string }) {
  if (!source) return null;
  if (source === "demo") return <DemoStamp className={className} />;
  if (source === "live")
    return (
      <Tip content={note ? `Read from ${note}` : "Live engine output"}>
        <span className={cn("inline-flex h-5 items-center gap-1 rounded-[4px] border border-line px-1.5 text-2xs font-medium text-ink-2", className)}>
          <span className="size-1.5 rounded-full bg-pass" aria-hidden /> Live
        </span>
      </Tip>
    );
  return (
    <span className={cn("inline-flex h-5 items-center gap-1 rounded-[4px] border border-line px-1.5 text-2xs font-medium text-muted", className)}>Not connected</span>
  );
}

/** Shown in place of content when an engine has no interface or is not configured. */
export function Unavailable({ title = "Not available in live mode", note, children, className }: { title?: ReactNode; note?: string; children?: ReactNode; className?: string }) {
  return (
    <div className={cn("flex gap-3 rounded-panel border border-dashed border-line-strong bg-paper px-4 py-4", className)} role="status">
      <Plug size={16} className="mt-0.5 shrink-0 text-muted" aria-hidden />
      <div className="min-w-0">
        <div className="text-sm font-medium text-ink">{title}</div>
        {note && <p className="mt-1 max-w-prose text-sm text-muted">{note}</p>}
        {children}
      </div>
    </div>
  );
}

/** A required caveat. Used for AegisQ framing and similar statements that must not be hidden. */
export function Caveat({ children, tone = "neutral", className }: { children: ReactNode; tone?: "neutral" | "warn" | "gate"; className?: string }) {
  const Icon = tone === "gate" ? ShieldAlert : AlertTriangle;
  return (
    <div
      className={cn(
        "flex gap-2.5 rounded-control border px-3 py-2.5 text-sm",
        tone === "neutral" && "border-line bg-sunken/50 text-ink-2",
        tone === "warn" && "border-inconclusive/30 bg-inconclusive-wash text-ink",
        tone === "gate" && "border-fail/30 bg-fail-wash text-ink",
        className,
      )}
    >
      <Icon size={15} className={cn("mt-0.5 shrink-0", tone === "gate" ? "text-fail" : tone === "warn" ? "text-inconclusive" : "text-muted")} aria-hidden />
      <div className="min-w-0 leading-snug">{children}</div>
    </div>
  );
}
