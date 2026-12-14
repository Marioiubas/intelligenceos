import { useId, type SVGProps } from "react";

/**
 * Commercial brand. Selected by the owner on 2026-12-14 (context2.md §17).
 * Trademark and domain clearance are still pending, so nothing here claims
 * the name is registered. Internal identifiers (package names, the `intelos`
 * binary, schemas, API paths, deployment URLs) deliberately keep the
 * IntelligenceOS engineering name.
 */
export const BRAND = {
  name: "Noetform",
  tagline: "Own your intelligence.",
  mission: "Intelligence should belong to you.",
  description: "Infrastructure for businesses to own, adapt and operate their AI.",
  positioning: "Your AI, on your hardware, with evidence.",
  sequence: "Own. Adapt. Verify.",
  studio: "Noetform Studio",
  research: "Noetform Research",
} as const;

/**
 * The mark is a 2×2 grid: three cells are the three places a model can run
 * (solid = owned, hatched = confidential, outline = external) and the fourth
 * is the ledger that records the decision. It doubles as a legend for the
 * location patterns used throughout the product. Geometry is unchanged from
 * the original; only the pattern id is now unique per instance, so several
 * marks on one page do not share a <pattern>.
 */
export function Mark({ size = 20, ...props }: { size?: number } & SVGProps<SVGSVGElement>) {
  const id = `nf-hatch-${useId().replace(/[^a-zA-Z0-9_-]/g, "")}`;
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 20 20"
      fill="none"
      aria-hidden="true"
      {...props}
    >
      <defs>
        <pattern id={id} width="3" height="3" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
          <rect width="1.2" height="3" fill="currentColor" />
        </pattern>
      </defs>
      <rect x="1" y="1" width="8" height="8" rx="1.5" fill="currentColor" />
      <rect x="11" y="1" width="8" height="8" rx="1.5" fill={`url(#${id})`} />
      <rect x="11.6" y="1.6" width="6.8" height="6.8" rx="1.1" stroke="currentColor" strokeWidth="1.2" fill="none" />
      <rect x="1.6" y="11.6" width="6.8" height="6.8" rx="1.1" stroke="currentColor" strokeWidth="1.2" />
      <path d="M11 13.5h8M11 17h5.5" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
    </svg>
  );
}

export function Wordmark({ className, suffix }: { className?: string; suffix?: string }) {
  return (
    <span className={className} style={{ display: "inline-flex", alignItems: "center", gap: 8 }}>
      <Mark />
      <span style={{ fontWeight: 650, letterSpacing: "-0.01em" }}>{BRAND.name}</span>
      {suffix ? <span style={{ fontWeight: 450, opacity: 0.6 }}>{suffix}</span> : null}
    </span>
  );
}

export type Maturity = "platform" | "research";

/**
 * The eight customer-facing capabilities and the engine behind each one.
 * They are capabilities of one product, not eight products. `research`
 * capabilities are never sold as platform features until validated and
 * integrated (context2.md §17).
 */
export const CAPABILITIES = [
  { id: "studio", name: "Studio", engine: "IntelligenceOS", maturity: "platform", outcome: "One workspace for models, evaluations, policy and evidence" },
  { id: "fabric", name: "Fabric", engine: "ComputeMesh", maturity: "platform", outcome: "Schedules evaluation, training and model jobs on machines you already own" },
  { id: "forma", name: "Forma", engine: "NeuralSurgeon", maturity: "platform", outcome: "Diagnoses training runs and adapts open models to your tasks" },
  { id: "evidence", name: "Evidence", engine: "CodeProof", maturity: "platform", outcome: "Task-specific pass, fail or inconclusive verdicts for code, models and agents" },
  { id: "boundary", name: "Boundary", engine: "Sandbox", maturity: "platform", outcome: "Constrains what agents and jobs may execute, reach and spend credentials on" },
  { id: "trust", name: "Trust", engine: "AegisQ", maturity: "platform", outcome: "Inventories cryptography and plans its migration; privacy mechanisms are under review" },
  { id: "vector", name: "Vector", engine: "Constellation", maturity: "research", outcome: "Research into placing work across mixed local accelerators; no validated speedup" },
  { id: "rehearsal", name: "Rehearsal", engine: "Chronos", maturity: "research", outcome: "Deterministic failure simulation; a model of infrastructure, not production proof" },
] as const satisfies readonly { id: string; name: string; engine: string; maturity: Maturity; outcome: string }[];

/**
 * The independently usable engines shown on the public site, each under its
 * capability name. `job` is customer copy and must stay within what the
 * engine does today: ComputeMesh schedules jobs across machines; it does not
 * pool their memory into one computer.
 */
export const ENGINES = [
  {
    id: "computemesh",
    capability: "Fabric",
    name: "ComputeMesh",
    job: "Schedules jobs across the computers you already own, with GPU-aware placement and retries",
    license: "MIT or Apache-2.0",
    repo: "https://github.com/Marioiubas/computemesh",
  },
  {
    id: "neuralsurgeon",
    capability: "Forma",
    name: "NeuralSurgeon",
    job: "Checks training runs and adapts open models to your data",
    license: "Apache-2.0",
    repo: "https://github.com/Marioiubas/NeuralSurgeon",
  },
  {
    id: "codeproof",
    capability: "Evidence",
    name: "CodeProof",
    job: "Checks that code, models and agents do what they claim, with evidence that can fail",
    license: "MIT",
    repo: "https://github.com/Marioiubas/codeproof",
  },
  {
    id: "sandbox",
    capability: "Boundary",
    name: "Sandbox",
    job: "Runs agents and jobs with brokered credentials, egress rules and tool authorization",
    license: "Apache-2.0",
    repo: "https://github.com/Marioiubas/sandbox",
  },
  {
    id: "aegisq",
    capability: "Trust",
    name: "AegisQ",
    job: "Inventories your cryptography and plans post-quantum migration",
    license: "Private until independently reviewed",
    repo: null,
  },
] as const;

export type EngineId = (typeof ENGINES)[number]["id"];
