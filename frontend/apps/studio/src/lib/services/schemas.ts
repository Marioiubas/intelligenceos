/**
 * Runtime schemas for every engine output the Studio reads.
 *
 * Field names follow the engines' own serialized formats exactly (audited
 * 2026-12-13): `intelos ... --format json`, ComputeMesh protocol.rs,
 * NeuralSurgeon ui/src/api.ts and meta.json, CodeProof model.rs
 * (VerificationReport 0.8.0), AegisQ schemas/aegisq-report.v1. Live
 * responses are parsed with these schemas, so a contract drift fails loudly
 * instead of rendering something wrong.
 */
import { z } from "zod";

/* ───────────────────────── Shared ───────────────────────── */

export const Verdict = z.enum(["pass", "fail", "inconclusive", "info"]);
export type Verdict = z.infer<typeof Verdict>;

export const Location = z.enum(["owned", "confidential", "external"]);
export type Location = z.infer<typeof Location>;

/* ──────────────────── Intelligence OS (intelos) ──────────────────── */

export const LedgerRecord = z.object({
  seq: z.number(),
  hash: z.string(),
  prev_hash: z.string(),
  recorded_at: z.string(),
  source: z.string(),
  subject: z.string(),
  kind: z.string(),
  status: Verdict,
  title: z.string(),
  detail: z.unknown().default({}),
  payload_sha256: z.string().nullish(),
});
export type LedgerRecord = z.infer<typeof LedgerRecord>;

export const PostureEntry = z.object({
  seq: z.number(),
  source: z.string(),
  subject: z.string(),
  kind: z.string(),
  status: Verdict,
  effective: Verdict,
  /**
   * What the entry contributes to its group's verdict, the group counts and
   * any gate: `effective`, except that a contract error turns a pass into
   * inconclusive. Older intelos builds omit it; use `countedStatus(entry)`.
   */
  counted_status: Verdict.optional(),
  stale: z.string().nullable(),
  recorded_at: z.string(),
  title: z.string(),
  /**
   * Evidence group (intelos src/contracts.rs). "simulation" only for records
   * that satisfy a registered contract (Chronos); everything else, including
   * every record from an intelos that predates groups, is operational.
   */
  group: z.enum(["operational", "simulation"]).default("operational"),
  /** Contract satisfied (simulation) or claimed without being satisfied. */
  contract: z.string().nullish(),
  /** Why a claimed contract failed; such an entry never counts as a pass. */
  contract_error: z.string().nullish(),
});
export type PostureEntry = z.infer<typeof PostureEntry>;

/**
 * The status an entry counts as: `counted_status` when intelos sends it,
 * otherwise derived the same way (a contract error never counts as a pass).
 * Indicators that summarise or colour verdicts use this, never `effective`.
 */
export function countedStatus(e: Pick<PostureEntry, "effective" | "counted_status" | "contract_error">): Verdict {
  if (e.counted_status) return e.counted_status;
  if (e.contract_error) return e.effective === "fail" ? "fail" : "inconclusive";
  return e.effective;
}

export const GroupPosture = z.object({
  verdict: Verdict,
  subjects: z.number(),
  pass: z.number(),
  fail: z.number(),
  inconclusive: z.number(),
  contract_errors: z.number(),
});
export type GroupPosture = z.infer<typeof GroupPosture>;

export const Posture = z.object({
  /**
   * With `verdict_scope: "operational"` this covers operational evidence
   * only. Older intelos builds omit `verdict_scope` and `groups`; their
   * verdict covered every entry.
   */
  verdict: Verdict,
  verdict_scope: z.literal("operational").optional(),
  groups: z.object({ operational: GroupPosture, simulation: GroupPosture }).optional(),
  generated_at: z.string(),
  entries: z.array(PostureEntry),
  /** Display filter (`status --source`); never changes a verdict. */
  shown: z.object({ source: z.string(), entries: z.number(), of: z.number() }).nullish(),
});
export type Posture = z.infer<typeof Posture>;

export const VerifyResult = z.object({
  ok: z.boolean(),
  records: z.number(),
  head: z.string().nullable(),
  error: z.string().nullable(),
});
export type VerifyResult = z.infer<typeof VerifyResult>;

export const ModelEvaluationRef = z.object({
  task: z.string(),
  status: Verdict.nullable(),
  seq: z.number().nullable(),
  score: z.number().nullable(),
  stale: z.string().nullable(),
});

export const ModelEntry = z.object({
  name: z.string(),
  provider: z.string(),
  location: Location,
  upstream: z.string().nullable(),
  license: z.string().nullable(),
  weights: z.string().nullable(),
  sha256: z.string().nullable(),
  weights_sha256: z.string().nullable(),
  weights_match: z.boolean().nullable(),
  evaluations: z.array(ModelEvaluationRef),
  /** Not emitted by `intelos models` today: comes from intelos.toml `base`. */
  base: z.string().nullish(),
});
export type ModelEntry = z.infer<typeof ModelEntry>;

export const Deployment = z.object({
  alias: z.string(),
  model: z.string(),
  task: z.string().nullable(),
  seq: z.number(),
  recorded_at: z.string(),
});
export type Deployment = z.infer<typeof Deployment>;

/** Response of POST /api/v1/deployments and /api/v1/deployments/{alias}/rollback (2xx). */
export const WriteOutcome = z.discriminatedUnion("outcome", [
  z.object({ outcome: z.literal("recorded"), seq: z.number(), title: z.string(), evaluation_seq: z.number().nullish() }),
  z.object({ outcome: z.literal("unchanged"), message: z.string() }),
]);
export type WriteOutcome = z.infer<typeof WriteOutcome>;

export const Deployments = z.object({
  current: z.record(z.string(), Deployment),
  history: z.array(LedgerRecord),
});
export type Deployments = z.infer<typeof Deployments>;

/** One entry of `by_day` in the control API's usage report (not emitted by the CLI). */
export const UsageByDay = z.object({
  day: z.string(),
  requests: z.number(),
  routed: z.number(),
  refused: z.number(),
  owned: z.number(),
  usd: z.number().nullable(),
});
export type UsageByDay = z.infer<typeof UsageByDay>;

export const Usage = z.object({
  requests: z.number(),
  by_decision: z.record(z.string(), z.number()),
  by_location: z.record(z.string(), z.number()),
  by_class: z.record(z.string(), z.number()),
  by_model: z.record(z.string(), z.number()),
  owned_share: z.number().nullable(),
  usd: z.number(),
  usd_unknown_requests: z.number(),
  /** Present only when read through the control API (`GET /api/v1/usage`). */
  by_day: z.array(UsageByDay).optional(),
});
export type Usage = z.infer<typeof Usage>;

export const EvalSummary = z.object({
  seq: z.number(),
  source: z.string(),
  status: Verdict,
  stale: z.string().nullable(),
  score: z.number().nullable(),
  ci_low: z.number().nullable(),
  usd_per_request: z.number().nullable(),
  p50_latency_ms: z.number().nullable(),
  model_sha256: z.string().nullable(),
});

export const RouteCandidate = z.object({
  model: z.string(),
  provider: z.string(),
  location: Location,
  eligible: z.boolean(),
  reasons: z.array(z.string()),
  evaluation: EvalSummary.nullable(),
});

export const RouteDecision = z.object({
  task: z.string().nullable(),
  data_class: z.string(),
  allowed_locations: z.array(Location),
  deployment: Deployment.nullable(),
  selected: z.string().nullable(),
  prefer: z.enum(["cost", "quality", "latency"]),
  candidates: z.array(RouteCandidate),
  refusal: z.string().nullable(),
});
export type RouteDecision = z.infer<typeof RouteDecision>;

export const PolicyStatus = z.object({
  policy_sha256: z.string(),
  approved: z.boolean(),
  approval_seq: z.number().nullable(),
  signed_by: z.string().nullable(),
  reason: z.string().nullable(),
  changes: z.array(z.unknown()),
});
export type PolicyStatus = z.infer<typeof PolicyStatus>;

/** Evaluation detail recorded under kind `model_evaluation`. */
export interface EvaluationDetail {
  task: string;
  model: string;
  metric: "exact_match" | "contains" | "json_fields";
  score: number;
  ci_low: number;
  ci_high: number;
  min_score: number;
  n: number;
  min_samples: number;
  p50_latency_ms?: number;
  usd_per_request?: number;
  dataset_sha256: string;
  model_sha256?: string;
  location: Location;
}

/* ──────────────────────────── ComputeMesh ──────────────────────────── */

export interface GpuInfo {
  index: number;
  name: string;
  vram_mb: number;
  kind: "cuda" | "metal" | "generic";
}

export interface NodeInfo {
  name: string;
  os: string;
  arch: string;
  cpus: number;
  slots: number;
  mem_mb: number;
  tags: string[];
  features?: string[];
  gpus?: GpuInfo[];
}

export interface WorkerView {
  id: number;
  info: NodeInfo;
  addr: string;
  busy_slots: number;
  reserved_mem_mb: number;
  running: number;
  completed: number;
  failed: number;
  connected_secs: number;
  busy_gpus?: number[];
  token?: { id: number; name?: string };
}

export interface JobView {
  id: number;
  name: string;
  total: number;
  pending: number;
  running: number;
  succeeded: number;
  failed: number;
  cancelled: number;
  elapsed_ms: number;
  finished: boolean;
  no_eligible_worker: boolean;
  durable: boolean;
  blocked_reasons: string[];
  depends_on?: number[];
  cancel_reason?: string;
}

export type TaskStatus = "Pending" | "Running" | "Succeeded" | "Failed" | "Cancelled";

export interface TaskView {
  slot: number;
  index: number;
  status: TaskStatus;
  attempts: number;
  worker?: string;
  last?: {
    exit_code?: number;
    duration_ms: number;
    stdout_tail: string;
    stderr_tail: string;
    error?: string;
  };
}

export interface StatusReport {
  workers: WorkerView[];
  jobs: JobView[];
  jobs_omitted: number;
}

/* ─────────────────────────── NeuralSurgeon ─────────────────────────── */

export const NsSeverity = z.enum(["error", "warning", "info"]);

export const NsRunSummary = z.object({
  id: z.string(),
  name: z.string(),
  steps: z.number(),
  created: z.string(),
  status: z.enum(["running", "ok", "error", "stopped"]),
  counts: z.object({ error: z.number(), warning: z.number(), info: z.number() }),
  parent: z.string().nullable().optional(),
});
export type NsRunSummary = z.infer<typeof NsRunSummary>;

export const NsFinding = z.object({
  id: z.string(),
  detector: z.string(),
  severity: NsSeverity,
  title: z.string(),
  summary: z.string(),
  step: z.number().nullable(),
  location: z.string().nullable(),
  causes: z.array(z.string()).default([]),
  fixes: z.array(z.string()).default([]),
  confidence: z.string().nullable().optional(),
});
export type NsFinding = z.infer<typeof NsFinding>;

export interface NsRunDetail extends NsRunSummary {
  model: string;
  num_params: number;
  optimizer: string;
  profile: "light" | "standard" | "full";
  duration_s: number;
  findings: NsFinding[];
  /** scalars: key → { steps, values }, e.g. loss, eval/loss, grad_norm, lr */
  scalars: Record<string, { steps: number[]; values: number[] }>;
  tune?: { base_id: string; dataset_id: string; train_rows: number; trainable_params: number };
}

export interface NsAdapter {
  id: string;
  name: string;
  version: number;
  parent: string | null;
  base_id: string;
  task: string;
  dataset_id: string;
  metrics: { steps: number; train_loss: number; eval_loss: number; best_eval_loss: number; best_eval_step: number };
  ok: boolean;
  trainable_params: number;
  findings: { detector: string; severity: "error" | "warning" | "info"; title: string; step: number }[];
}

/* ───────────────────────────── CodeProof ───────────────────────────── */

export type CpSeverity = "critical" | "high" | "medium" | "low";

export interface CpFinding {
  kind: string;
  rule: string; // CP001…CP015
  severity: CpSeverity;
  confidence: "high" | "medium" | "low";
  file: string;
  line: number;
  message: string;
}

export interface CpRequirement {
  id: string;
  title: string;
  criticality: "critical" | "high" | "medium" | "low";
  status: "verified" | "failed" | "weak" | "inconclusive" | "not_tested" | "not_applicable";
  evidence_level: "none" | "traced" | "tested" | "confirmed";
  matched_tests: string[];
  surviving_mutants: number;
  reasons: string[];
}

export interface CpReport {
  id: string;
  schema_version: string;
  tool_version: string;
  project_name: string;
  generated_at: string;
  git_commit: string | null;
  verdict: Exclude<Verdict, "info">;
  trust_score: number;
  files_scanned: number;
  test_cases_found: number;
  authenticity: "unsigned_sha256_integrity_only" | "ed25519_signed_sha256";
  signature_key_id: string | null;
  execution_mode: "static_only" | "trusted_local" | "isolated";
  mutation: { tested: number; killed: number; survived: number; timeouts: number } | null;
  requirements: CpRequirement[];
  findings: CpFinding[];
  limitations: string[];
  /** Acceptance-layer checks (AcceptanceReport 1.0.0), when present */
  checks?: {
    id: string;
    title: string;
    kind: "static" | "observed" | "statistical" | "judgment" | "formal";
    verdict: Verdict;
    estimate?: { metric: string; value: number; lower: number; upper: number; confidence: number; n: number };
  }[];
}

/* ────────────────────────────── AegisQ ────────────────────────────── */

export type AqStatus =
  | "classically-broken"
  | "quantum-vulnerable"
  | "reduced-margin"
  | "hybrid"
  | "quantum-resistant"
  | "unknown";

export type AqPriority = "critical" | "high" | "medium" | "low" | "info";

export type AqUsage =
  | "key-establishment"
  | "data-encryption"
  | "authentication"
  | "transaction-signing"
  | "code-or-document-signing"
  | "integrity"
  | "unknown";

export interface AqFinding {
  fingerprint: string;
  asset_type: "algorithm" | "certificate" | "protocol" | "key-material" | "library";
  algorithm: { name: string; family: string; classical_bits: number | null; nist_quantum_level: number | null; status: AqStatus } | null;
  usage: AqUsage;
  location: { path: string; line: number | null };
  evidence: string;
  detector: string;
  confidence: "high" | "medium" | "low";
  assessment: {
    priority: AqPriority;
    score: number; // 0–100, a ranking, not a probability
    status: AqStatus;
    scope: string;
    exposure: { horizon: "confidentiality" | "authentication" | "non-repudiation"; horizon_years: number; probability: number } | null;
    recommendation: string;
  };
}

export interface AqReport {
  tool: "aegisq";
  version: string;
  generated: string;
  subject: string;
  assumptions: { data_lifetime_years: number; migration_years: number; crqc_cdf_is_illustrative_default: boolean };
  summary: {
    total: number;
    by_priority: Record<AqPriority, number>;
    by_status: Record<string, number>;
    by_asset: Record<string, number>;
    action_required: number;
    pq_safe: number;
  };
  findings: AqFinding[];
  warnings: string[];
}

export interface AqProbeResult {
  target: string;
  outcome: "ok" | "failed" | "unreachable" | "unresolved" | "refused" | "skipped";
  protocol: "TLSv1.3" | "TLSv1.2" | "SSH" | null;
  negotiated_group: string | null;
  offered_groups: string[];
  cipher_suite: string | null;
  certificate: { subject: string; issuer: string; not_after: string; public_key: string; signature_algorithm: string } | null;
  notes: string[];
}

export interface AqPolicyEntry {
  state: "violation" | "pending" | "waived" | "suppressed";
  rule_id: string;
  severity: AqPriority;
  description: string;
  deadline: string | null;
  asset: string;
  path: string;
}

/* ────────────────── Platform objects with no engine yet ────────────────── */

export interface AgentDef {
  id: string;
  name: string;
  purpose: string;
  model_alias: string;
  data_class: "public" | "confidential" | "restricted";
  tools: { name: string; kind: "read" | "write" | "external"; approval: "none" | "human" }[];
  knowledge: string[];
  /** contract.id is the agent's name under [[agents]] in intelos.toml; its agent_contract evidence is looked up by it. */
  contract: { id: string; status: Verdict | null; seq: number | null };
  runs_7d: number;
}

export interface KnowledgeSource {
  id: string;
  name: string;
  kind: "documents" | "database" | "tickets" | "wiki" | "code";
  data_class: "public" | "confidential" | "restricted";
  items: number;
  digest: string;
  synced_at: string;
  used_by: string[];
}

export interface WorkflowDef {
  id: string;
  name: string;
  trigger: string;
  steps: { id: string; label: string; kind: "trigger" | "model" | "agent" | "gate" | "human" | "action"; ref?: string }[];
  edges: [string, string][];
}

/* ───── Agent contracts (intelos agent check → kind agent_contract) ───── */

/** One contract as `intelos agent check` records it: its spec plus what was observed. */
export const AgentContractResult = z.object({
  id: z.string(),
  kind: z.string(),
  max: z.number().default(0),
  tools: z.array(z.string()).nullish(),
  limit: z.number().nullish(),
  tool: z.string().nullish(),
  prior: z.string().nullish(),
  fields: z.array(z.string()).nullish(),
  violations: z.number(),
  /** Up to 20 ids of the runs that broke it. */
  run_ids: z.array(z.string()).default([]),
});
export type AgentContractResult = z.infer<typeof AgentContractResult>;

/** The `detail` of an agent_contract record (src/agent.rs `record`). */
export const AgentContractDetail = z.object({
  agent: z.object({
    name: z.string(),
    version: z.string().nullish(),
    config_sha256: z.string().nullish(),
    config: z.object({ path: z.string(), sha256: z.string() }).nullish(),
  }),
  traces: z.object({ path: z.string(), sha256: z.string() }),
  trials: z.number(),
  errors: z.number(),
  completed: z.number(),
  min_trials: z.number(),
  contracts: z.array(AgentContractResult),
  limitations: z.array(z.string()).default([]),
  generated_at: z.string().nullish(),
});
export type AgentContractDetail = z.infer<typeof AgentContractDetail>;

/** The newest agent_contract record for one agent, with staleness from the posture. */
export interface AgentContractEvidence {
  seq: number;
  recorded_at: string;
  title: string;
  status: Verdict;
  /** The posture's verdict: inconclusive when a bound file (traces, config) changed. */
  effective: Verdict;
  stale: string | null;
  detail: AgentContractDetail;
  /** How many agent_contract records exist for this agent, newest included. */
  history: number;
}
