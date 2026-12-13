/**
 * The Studio's service contract. Pages depend only on this interface; the
 * demo adapter (mock/) and the live adapter (live.ts → /api/live → server
 * bridge) both implement it. Every result carries its provenance so the UI
 * can mark demonstration data and unavailable capabilities explicitly.
 */
import type { Engine } from "./capabilities";
import type {
  AgentDef,
  AqPolicyEntry,
  AqProbeResult,
  AqReport,
  CpReport,
  Deployments,
  JobView,
  KnowledgeSource,
  LedgerRecord,
  ModelEntry,
  NsAdapter,
  NsRunDetail,
  NsRunSummary,
  PolicyStatus,
  Posture,
  RouteDecision,
  StatusReport,
  TaskView,
  Usage,
  VerifyResult,
  WorkflowDef,
} from "./schemas";

export type Source = "demo" | "live" | "unavailable";

export interface Sourced<T> {
  /** null only when source is "unavailable" */
  data: T | null;
  source: Source;
  engine: Engine;
  /** Why it is unavailable, or what the live data was read from. */
  note?: string;
  fetchedAt: string;
}

export interface LedgerQuery {
  source?: string;
  subject?: string;
  kind?: string;
  status?: string;
  limit?: number;
}

/** One day of gateway traffic. intelos has no per-day breakdown yet, so live mode reports this as unavailable. */
export interface UsageDay {
  day: string;
  owned: number;
  confidential: number;
  external: number;
  refused: number;
}

export interface RouteRequest {
  task?: string;
  data_class?: string;
  model?: string;
}

export interface ChatRequest extends RouteRequest {
  messages: { role: "system" | "user" | "assistant"; content: string }[];
}

export interface ChatResult {
  ok: boolean;
  content: string | null;
  model: string | null;
  location: string | null;
  data_class: string | null;
  latency_ms: number;
  usage?: { prompt_tokens: number; completion_tokens: number };
  /** Present when the gateway refused the request (403 policy_denied). */
  refusal?: { message: string; decision?: RouteDecision };
}

export interface MeshJobDetail {
  job: JobView & { command?: string; submitted?: string };
  tasks: TaskView[];
  truncated: boolean;
}

export interface StudioApi {
  // Intelligence OS control plane
  posture(): Promise<Sourced<Posture>>;
  ledger(q?: LedgerQuery): Promise<Sourced<LedgerRecord[]>>;
  record(seq: number): Promise<Sourced<LedgerRecord>>;
  verify(): Promise<Sourced<VerifyResult>>;
  models(): Promise<Sourced<ModelEntry[]>>;
  deployments(): Promise<Sourced<Deployments>>;
  usage(): Promise<Sourced<Usage>>;
  usageDaily(): Promise<Sourced<UsageDay[]>>;
  /** The workspace policy file (intelos.toml), read-only. */
  policyFile(): Promise<Sourced<string>>;
  route(req: RouteRequest): Promise<Sourced<RouteDecision>>;
  policy(): Promise<Sourced<PolicyStatus>>;
  chat(req: ChatRequest): Promise<Sourced<ChatResult>>;

  // ComputeMesh
  meshStatus(): Promise<Sourced<StatusReport>>;
  meshJob(id: number): Promise<Sourced<MeshJobDetail>>;

  // NeuralSurgeon
  nsRuns(): Promise<Sourced<NsRunSummary[]>>;
  nsRun(id: string): Promise<Sourced<NsRunDetail>>;
  nsAdapters(): Promise<Sourced<NsAdapter[]>>;

  // CodeProof
  cpReports(): Promise<Sourced<CpReport[]>>;

  // AegisQ
  aqReport(): Promise<Sourced<AqReport>>;
  aqProbes(): Promise<Sourced<AqProbeResult[]>>;
  aqPolicy(): Promise<Sourced<{ pack: string; passed: boolean; entries: AqPolicyEntry[] }>>;

  // Platform objects that have no engine yet (design-only)
  agents(): Promise<Sourced<AgentDef[]>>;
  knowledge(): Promise<Sourced<KnowledgeSource[]>>;
  workflows(): Promise<Sourced<WorkflowDef[]>>;
}
