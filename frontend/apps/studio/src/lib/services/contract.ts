/**
 * The Studio's service contract. Pages depend only on this interface; the
 * demo adapter (mock/) and the live adapter (live.ts → /api/live → server
 * bridge) both implement it. Every result carries its provenance so the UI
 * can mark demonstration data and unavailable capabilities explicitly.
 */
import type { Engine } from "./capabilities";
import type {
  AgentContractEvidence,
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

/**
 * One UTC day of gateway traffic. Live mode reads this from the control API's
 * `usage.by_day`, which splits traffic into owned and not owned only, so
 * `confidential` and `external` are present in the demonstration data and
 * absent (undefined) in live data. The CLI bridge has no per-day series.
 */
export interface UsageDay {
  day: string;
  /** All requests, routed and refused. */
  requests: number;
  routed: number;
  refused: number;
  /** Routed requests that ran on owned hardware. */
  owned: number;
  confidential?: number;
  external?: number;
  /** Priced spend; excludes requests with unknown token usage. */
  usd: number | null;
}

/** Which backend live mode reads through, as the Studio server reports it. Never carries a credential. */
export interface BackendInfo {
  kind: "demo" | "api" | "cli";
  /** host[:port] of INTELOS_API_URL when kind is "api". */
  apiHost: string | null;
  tokenConfigured: boolean;
  /** Whether the CLI bridge variables (INTELOS_BIN, INTELOS_WORKSPACE) are set. */
  cliConfigured: boolean;
  /** From GET /api/v1/health; false whenever the API is not configured or not reachable. */
  writesEnabled: boolean;
  /** One sentence: why writes are on or off, and what to configure. */
  writesReason: string;
  version: string | null;
  workspace: string | null;
  records: number | null;
  /** Set when the control API is configured but its health check failed. */
  healthError: string | null;
}

/** Custom header the Studio's own pages send with every deployment write (CSRF check). */
export const STUDIO_WRITE_HEADER = "x-studio-write";

export interface DeployRequest {
  alias: string;
  model: string;
  task?: string;
}

/**
 * The result of a deployment write. A refusal is a normal outcome, shown
 * verbatim; "disabled" means nothing was sent or the server does not accept
 * writes. Transport and server errors are thrown, never folded into success.
 */
export type WriteResult =
  | { outcome: "recorded"; seq: number; title: string; evaluation_seq: number | null }
  | { outcome: "unchanged"; message: string }
  | { outcome: "refused"; message: string }
  | { outcome: "disabled"; message: string };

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
  /** Which live backend is in use and whether it accepts writes. */
  backend(): Promise<Sourced<BackendInfo>>;
  /** Evidence-gated writes. Only the control API performs them; every other adapter answers "disabled". */
  deploy(req: DeployRequest): Promise<WriteResult>;
  rollback(alias: string): Promise<WriteResult>;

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

  /** Newest agent_contract evidence per agent (intelos agent check), with staleness. */
  agentContracts(): Promise<Sourced<AgentContractEvidence[]>>;

  // Platform objects that have no engine yet (design-only)
  agents(): Promise<Sourced<AgentDef[]>>;
  knowledge(): Promise<Sourced<KnowledgeSource[]>>;
  workflows(): Promise<Sourced<WorkflowDef[]>>;
}
