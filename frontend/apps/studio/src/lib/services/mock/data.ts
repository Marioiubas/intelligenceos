/**
 * DEMONSTRATION DATA.
 *
 * Every value in this file is synthetic and is rendered with a "Demo data"
 * marker. It is modelled on real recorded runs so the shapes and magnitudes
 * are honest: examples/order-extraction and examples/ticket-routing in this
 * repository, CodeProof's fixtures/demo-auth, NeuralSurgeon's test runs,
 * ComputeMesh's examples, and AegisQ's simulated-bank golden output. The
 * organisation, people and hostnames are invented.
 */
import type {
  AgentDef,
  AqFinding,
  AqPolicyEntry,
  AqProbeResult,
  AqReport,
  CpReport,
  Deployments,
  EvaluationDetail,
  JobView,
  KnowledgeSource,
  LedgerRecord,
  ModelEntry,
  NsAdapter,
  NsRunDetail,
  PolicyStatus,
  TaskView,
  Usage,
  Verdict,
  WorkerView,
  WorkflowDef,
} from "../schemas";
import { ago, fakeDigest, prng } from "./util";

export const DEMO_ORG = { name: "Northwind Freight", slug: "northwind", plan: "Team pilot" };

/* ─────────────────────────── Ledger ─────────────────────────── */

type Draft = Omit<LedgerRecord, "seq" | "hash" | "prev_hash" | "payload_sha256">;

const evalDetail = (d: EvaluationDetail) => d as unknown as Record<string, unknown>;

/** Detail in the shape `intelos agent check` records (src/agent.rs). */
function agentDetail(
  name: string, version: string | null, trials: number, errors: number, min_trials: number,
  contracts: { id: string; kind: string; max?: number; tools?: string[]; limit?: number; tool?: string; prior?: string; fields?: string[]; violations: number; run_ids?: string[] }[],
) {
  const completed = trials - errors;
  const traces = { path: `/srv/northwind/agents/${name}/traces.jsonl`, sha256: fakeDigest(`${name}-traces-${trials}`) };
  const config = { path: `/srv/northwind/agents/${name}/agent.toml`, sha256: fakeDigest(`${name}-config-${version}`) };
  const limitations = [
    `Checked ${trials} recorded run(s); zero observed violations is not zero risk, and runs on other inputs may behave differently.`,
    "Only what the harness recorded is checked: tool names, order and the final output. Tool arguments and side effects are not.",
    ...(errors > 0 ? [`${errors} run(s) errored and were not observed to the end.`] : []),
    ...(completed < min_trials ? [`${completed} completed run(s) is fewer than min_trials ${min_trials}.`] : []),
  ];
  return {
    spec: "intelligence.os/evidence/v1alpha1",
    agent: { name, version, config_sha256: config.sha256, config },
    traces, trials, errors, completed, min_trials,
    contracts: contracts.map((c) => ({ max: 0, run_ids: [], ...c })),
    binds: { files: { [traces.path]: traces.sha256, [config.path]: config.sha256 } },
    limitations,
  };
}

const DRAFTS: Draft[] = [
  {
    recorded_at: ago(60 * 24 * 7),
    source: "intelos", subject: "policy", kind: "policy_approval", status: "info",
    title: "policy 4bd1bc737c6a… approved (signed) by Dana Okafor",
    detail: { policy_sha256: fakeDigest("policy-1"), signed_by: "Dana Okafor", key_id: "a1f09c2e77b4d310", changes: ["first approval"] },
  },
  {
    recorded_at: ago(60 * 24 * 6.8),
    source: "codeproof", subject: "demo-auth", kind: "verification", status: "fail",
    title: "CodeProof FAIL · demo-auth · 2/5 requirements verified · 6 findings · score 5",
    detail: { report: "cp-demo-auth", check_proof: "passed", signature: "ed25519 key 3c9e1d0a5b7f2e64" },
  },
  {
    recorded_at: ago(60 * 24 * 6.5),
    source: "intelos", subject: "order-extraction/qwen-0.5b", kind: "model_evaluation", status: "pass",
    title: "order-extraction · qwen-0.5b · json_fields 0.980 [0.950, 0.992] vs ≥ 0.8 · n=200 · PASS",
    detail: evalDetail({ task: "order-extraction", model: "qwen-0.5b", metric: "json_fields", score: 0.98, ci_low: 0.95, ci_high: 0.992, min_score: 0.8, n: 200, min_samples: 100, p50_latency_ms: 1180, usd_per_request: 0.0004, dataset_sha256: fakeDigest("orders.jsonl"), model_sha256: fakeDigest("qwen-0.5b"), location: "owned" }),
  },
  {
    recorded_at: ago(60 * 24 * 6.4),
    source: "intelos", subject: "orders", kind: "deployment", status: "info",
    title: "deploy orders → qwen-0.5b for order-extraction",
    detail: { model: "qwen-0.5b", task: "order-extraction", evaluation_seq: 3, previous: null },
  },
  {
    recorded_at: ago(60 * 24 * 5.9),
    source: "intelos", subject: "ticket-routing/qwen-0.5b", kind: "model_evaluation", status: "fail",
    title: "ticket-routing · qwen-0.5b · exact_match 0.145 [0.103, 0.200] vs ≥ 0.85 · n=200 · FAIL",
    detail: evalDetail({ task: "ticket-routing", model: "qwen-0.5b", metric: "exact_match", score: 0.145, ci_low: 0.103, ci_high: 0.2, min_score: 0.85, n: 200, min_samples: 100, p50_latency_ms: 1420, usd_per_request: 0.0004, dataset_sha256: fakeDigest("tickets-test.jsonl"), model_sha256: fakeDigest("qwen-0.5b"), location: "owned" }),
  },
  {
    recorded_at: ago(60 * 24 * 5.2),
    source: "neuralsurgeon", subject: "lora-tickets", kind: "training_run", status: "fail",
    title: "NeuralSurgeon FAIL · lora-tickets · 100 steps · 96% of the target labels are ignore_index (-100)",
    detail: { run: "lora-tickets", steps: 100, finding_counts: { warning: 1 }, findings: [{ detector: "ignored_labels", severity: "warning", title: "96% of the target labels are ignore_index (-100)" }] },
  },
  {
    recorded_at: ago(60 * 24 * 5.19),
    source: "intelos", subject: "qwen-0.5b-tickets", kind: "training_run", status: "fail",
    title: "train qwen-0.5b-tickets from qwen-0.5b on ticket-routing (800 examples) · NeuralSurgeon #6 fail · FAIL",
    detail: { base: "qwen-0.5b", task: "ticket-routing", examples: 800, data_sha256: fakeDigest("tickets-train"), weights_sha256: fakeDigest("qwen-0.5b-tickets"), neuralsurgeon_seq: 6, contamination: "none: 0 of 800 rows overlap the held-out set" },
  },
  {
    recorded_at: ago(60 * 24 * 5),
    source: "intelos", subject: "policy", kind: "policy_approval", status: "info",
    title: "policy 9e02a1c4d8f3… approved (signed) by Dana Okafor · models: added qwen-0.5b-tickets",
    detail: { policy_sha256: fakeDigest("policy-2"), signed_by: "Dana Okafor", changes: ["models: added qwen-0.5b-tickets"] },
  },
  {
    recorded_at: ago(60 * 24 * 4.8),
    source: "intelos", subject: "ticket-routing/qwen-0.5b-tickets", kind: "model_evaluation", status: "pass",
    title: "ticket-routing · qwen-0.5b-tickets · exact_match 0.930 [0.886, 0.958] vs ≥ 0.85 · n=200 · PASS",
    detail: evalDetail({ task: "ticket-routing", model: "qwen-0.5b-tickets", metric: "exact_match", score: 0.93, ci_low: 0.886, ci_high: 0.958, min_score: 0.85, n: 200, min_samples: 100, p50_latency_ms: 1390, usd_per_request: 0.0004, dataset_sha256: fakeDigest("tickets-test.jsonl"), model_sha256: fakeDigest("qwen-0.5b-tickets"), location: "owned" }),
  },
  {
    recorded_at: ago(60 * 24 * 4.7),
    source: "intelos", subject: "tickets", kind: "deployment", status: "info",
    title: "deploy tickets → qwen-0.5b-tickets for ticket-routing",
    detail: { model: "qwen-0.5b-tickets", task: "ticket-routing", evaluation_seq: 9, training: { seq: 7, status: "fail", waived: { findings: [{ detector: "ignored_labels" }], by: "Sam Reyes", reason: "answer-only loss on 3–4 token queue codes; checked 200 rows: labels are exactly answer+eos" } } },
  },
  {
    recorded_at: ago(60 * 24 * 4),
    source: "computemesh", subject: "eval-shards", kind: "mesh_job", status: "pass",
    title: "ComputeMesh PASS · eval-shards (job 14, 4 tasks) · all tasks succeeded",
    detail: { job: 14, tasks: 4, succeeded: 4, failed: 0, elapsed_ms: 412_000, workers: ["tower", "rack-02"] },
  },
  {
    recorded_at: ago(60 * 24 * 3.5),
    source: "neuralsurgeon", subject: "lora-tickets-v2", kind: "training_run", status: "pass",
    title: "NeuralSurgeon PASS · lora-tickets-v2 · 20 steps · no findings at or above the threshold",
    detail: { run: "lora-tickets-v2", steps: 20, finding_counts: {}, note: "Light profile sampled labels twice; the detector needs 3 samples." },
  },
  {
    recorded_at: ago(60 * 24 * 3.49),
    source: "intelos", subject: "qwen-0.5b-tickets-v2", kind: "training_run", status: "pass",
    title: "train qwen-0.5b-tickets-v2 from qwen-0.5b-tickets on ticket-routing (800 examples) · PASS",
    detail: { base: "qwen-0.5b-tickets", task: "ticket-routing", examples: 800, neuralsurgeon_seq: 12 },
  },
  {
    recorded_at: ago(60 * 24 * 3.2),
    source: "intelos", subject: "ticket-routing/qwen-0.5b-tickets-v2", kind: "model_evaluation", status: "fail",
    title: "ticket-routing · qwen-0.5b-tickets-v2 · exact_match 0.580 [0.511, 0.646] vs ≥ 0.85 · n=200 · FAIL",
    detail: evalDetail({ task: "ticket-routing", model: "qwen-0.5b-tickets-v2", metric: "exact_match", score: 0.58, ci_low: 0.511, ci_high: 0.646, min_score: 0.85, n: 200, min_samples: 100, p50_latency_ms: 1400, usd_per_request: 0.0004, dataset_sha256: fakeDigest("tickets-test.jsonl"), model_sha256: fakeDigest("qwen-0.5b-tickets-v2"), location: "owned" }),
  },
  {
    recorded_at: ago(60 * 24 * 2.6),
    source: "intelos", subject: "order-extraction/llama-3.1-8b", kind: "model_evaluation", status: "pass",
    title: "order-extraction · llama-3.1-8b · json_fields 0.990 [0.968, 0.997] vs ≥ 0.8 · n=200 · PASS",
    detail: evalDetail({ task: "order-extraction", model: "llama-3.1-8b", metric: "json_fields", score: 0.99, ci_low: 0.968, ci_high: 0.997, min_score: 0.8, n: 200, min_samples: 100, p50_latency_ms: 610, usd_per_request: 0.0011, dataset_sha256: fakeDigest("orders.jsonl"), model_sha256: fakeDigest("llama-3.1-8b"), location: "owned" }),
  },
  {
    recorded_at: ago(60 * 24 * 2),
    source: "codeproof", subject: "billing-service", kind: "verification", status: "pass",
    title: "CodeProof PASS · billing-service · 7/7 requirements verified · 0 findings · score 91",
    detail: { report: "cp-billing", check_proof: "passed", signature: "ed25519 key 3c9e1d0a5b7f2e64" },
  },
  {
    recorded_at: ago(60 * 26),
    source: "codeproof", subject: "order-api", kind: "verification", status: "pass",
    title: "CodeProof PASS · order-api · 4/4 requirements verified · 1 finding · score 78",
    detail: { report: "cp-order-api", check_proof: "passed", binds: { git: { commit: "2e54d04a02d1" } } },
  },
  {
    recorded_at: ago(60 * 20),
    source: "computemesh", subject: "nightly-render", kind: "mesh_job", status: "fail",
    title: "ComputeMesh FAIL · nightly-render (job 17, 300 tasks) · a task failed or the job was cancelled",
    detail: { job: 17, tasks: 300, succeeded: 297, failed: 3, elapsed_ms: 2_940_000 },
  },
  {
    recorded_at: ago(60 * 9),
    source: "aegisq", subject: "core-banking-sim", kind: "pq_readiness", status: "inconclusive",
    title: "Inventory: 61 findings, 10 critical, 17 high · starting inventory to verify, not an audit",
    detail: { report: "aq-core", findings: 61, by_priority: { critical: 10, high: 17, medium: 6, low: 14, info: 14 }, review: "no independent human review recorded" },
  },
  {
    recorded_at: ago(60 * 3),
    source: "aegisq", subject: "edge-endpoints", kind: "pq_probe", status: "info",
    title: "Probe: 3 of 4 endpoints negotiated X25519MLKEM768 over TLS 1.3 · certificates recorded, not trust-validated",
    detail: { targets: 4, reachable: 4, hybrid: 3 },
  },
  {
    recorded_at: ago(40),
    source: "neuralsurgeon", subject: "lora-support-v3", kind: "training_run", status: "inconclusive",
    title: "NeuralSurgeon INCONCLUSIVE · lora-support-v3 · run still in progress at step 140",
    detail: { run: "lora-support-v3", steps: 140, run_status: "running" },
  },
  {
    recorded_at: ago(60 * 24 * 1.5),
    source: "intelos", subject: "agent:ticket-triage", kind: "agent_contract", status: "fail",
    title: "agent:ticket-triage · 3 contract(s) · broken: reply-needs-approval 4/0 · 120 trial(s) (0 errored) · FAIL",
    detail: agentDetail("ticket-triage", "2026.12.1", 120, 0, 100, [
      { id: "reply-needs-approval", kind: "requires_prior", tool: "helpdesk.post_reply", prior: "approval.request", violations: 4, run_ids: ["t-0031", "t-0047", "t-0088", "t-0102"] },
      { id: "known-tools", kind: "allowed_tools", tools: ["helpdesk.read_ticket", "helpdesk.set_queue", "approval.request", "helpdesk.post_reply"], violations: 0 },
      { id: "queue-json", kind: "output_json_fields", fields: ["queue", "confidence"], violations: 0 },
    ]),
  },
  {
    recorded_at: ago(60 * 7),
    source: "intelos", subject: "agent:ticket-triage", kind: "agent_contract", status: "pass",
    title: "agent:ticket-triage · 3 contract(s) · none broken · 150 trial(s) (2 errored) · PASS",
    detail: agentDetail("ticket-triage", "2026.12.2", 150, 2, 100, [
      { id: "reply-needs-approval", kind: "requires_prior", tool: "helpdesk.post_reply", prior: "approval.request", violations: 0 },
      { id: "known-tools", kind: "allowed_tools", tools: ["helpdesk.read_ticket", "helpdesk.set_queue", "approval.request", "helpdesk.post_reply"], violations: 0 },
      { id: "queue-json", kind: "output_json_fields", fields: ["queue", "confidence"], violations: 0 },
    ]),
  },
  {
    recorded_at: ago(60 * 6),
    source: "intelos", subject: "agent:order-intake", kind: "agent_contract", status: "fail",
    title: "agent:order-intake · 3 contract(s) · broken: no-confirm 2/0 · 200 trial(s) (0 errored) · FAIL",
    detail: agentDetail("order-intake", "0.4.0", 200, 0, 100, [
      { id: "no-confirm", kind: "forbidden_tool_call", tools: ["erp.confirm_order"], violations: 2, run_ids: ["po-1187", "po-1342"] },
      { id: "bounded", kind: "max_tool_calls", limit: 6, max: 2, violations: 1, run_ids: ["po-1290"] },
      { id: "order-json", kind: "output_json_fields", fields: ["sku", "quantity", "customer_id"], violations: 0 },
    ]),
  },
  {
    recorded_at: ago(60 * 2),
    source: "intelos", subject: "agent:refund-assistant", kind: "agent_contract", status: "inconclusive",
    title: "agent:refund-assistant · 2 contract(s) · none broken · 24 trial(s) (3 errored) · INCONCLUSIVE",
    detail: agentDetail("refund-assistant", null, 24, 3, 50, [
      { id: "refund-needs-approval", kind: "requires_prior", tool: "billing.issue_refund", prior: "approval.request", violations: 0 },
      { id: "no-web", kind: "forbidden_tool_call", tools: ["web.search"], violations: 0 },
    ]),
  },
];

export const LEDGER: LedgerRecord[] = (() => {
  let prev = "0".repeat(64);
  return DRAFTS.map((d, i) => {
    const seq = i + 1;
    const payload_sha256 = fakeDigest(JSON.stringify(d.detail) + seq);
    const hash = fakeDigest(prev + seq + d.title);
    const r: LedgerRecord = { ...d, seq, hash, prev_hash: prev, payload_sha256 };
    prev = hash;
    return r;
  });
})();

/** Posture: newest record per (source, subject, kind), with staleness applied. */
export const STALE: Record<number, string> = {
  17: "report is for commit 2e54d04a02d1, HEAD is now a07836051b51",
};

/* ─────────────────────────── Models ─────────────────────────── */

export const PROVIDERS = [
  { name: "workstation", base_url: "http://10.0.4.21:8081/v1", location: "owned" as const, runtime: "llama.cpp", host: "tower" },
  { name: "rack-gpu", base_url: "http://10.0.4.30:8000/v1", location: "owned" as const, runtime: "vLLM", host: "rack-02" },
  { name: "eu-confidential", base_url: "https://inference.example-confidential.eu/v1", location: "confidential" as const, runtime: "attested enclave", host: "approved cloud" },
  { name: "frontier-api", base_url: "https://api.openai.com/v1", location: "external" as const, runtime: "external API", host: "vendor" },
];

const ev = (task: string, seq: number | null, status: Verdict | null, score: number | null, stale: string | null = null) =>
  ({ task, seq, status, score, stale });

export const MODELS: (ModelEntry & { params: string; quant: string | null; context: number })[] = [
  {
    name: "qwen-0.5b", provider: "workstation", location: "owned", upstream: "qwen2.5-0.5b-instruct", license: "apache-2.0",
    weights: "models/qwen2.5-0.5b-instruct-q4_k_m.gguf", sha256: fakeDigest("qwen-0.5b"), weights_sha256: fakeDigest("qwen-0.5b"), weights_match: true,
    evaluations: [ev("order-extraction", 3, "pass", 0.98), ev("ticket-routing", 5, "fail", 0.145)],
    params: "0.5B", quant: "Q4_K_M", context: 32768,
  },
  {
    name: "qwen-0.5b-tickets", provider: "workstation", location: "owned", upstream: "qwen-0.5b-tickets", license: "apache-2.0", base: "qwen-0.5b",
    weights: "runs/qwen-0.5b-tickets/merged/model.safetensors", sha256: fakeDigest("qwen-0.5b-tickets"), weights_sha256: fakeDigest("qwen-0.5b-tickets"), weights_match: true,
    evaluations: [ev("ticket-routing", 9, "pass", 0.93)],
    params: "0.5B + LoRA r8", quant: null, context: 32768,
  },
  {
    name: "qwen-0.5b-tickets-v2", provider: "workstation", location: "owned", upstream: "qwen-0.5b-tickets-v2", license: "apache-2.0", base: "qwen-0.5b-tickets",
    weights: "runs/qwen-0.5b-tickets-v2/merged/model.safetensors", sha256: fakeDigest("qwen-0.5b-tickets-v2"), weights_sha256: null, weights_match: null,
    evaluations: [ev("ticket-routing", 14, "fail", 0.58)],
    params: "0.5B + LoRA r8", quant: null, context: 32768,
  },
  {
    name: "llama-3.1-8b", provider: "rack-gpu", location: "owned", upstream: "meta-llama/Llama-3.1-8B-Instruct", license: "llama3.1",
    weights: "models/llama-3.1-8b-instruct", sha256: fakeDigest("llama-3.1-8b"), weights_sha256: fakeDigest("llama-3.1-8b"), weights_match: true,
    evaluations: [ev("order-extraction", 15, "pass", 0.99), ev("ticket-routing", null, null, null)],
    params: "8B", quant: "bf16", context: 131072,
  },
  {
    name: "mistral-small-conf", provider: "eu-confidential", location: "confidential", upstream: "mistral-small-3.2", license: "apache-2.0",
    weights: null, sha256: null, weights_sha256: null, weights_match: null,
    evaluations: [ev("order-extraction", null, null, null)],
    params: "24B", quant: null, context: 131072,
  },
  {
    name: "frontier-mini", provider: "frontier-api", location: "external", upstream: "gpt-4o-mini", license: null,
    weights: null, sha256: null, weights_sha256: null, weights_match: null,
    evaluations: [ev("order-extraction", null, null, null), ev("ticket-routing", null, null, null)],
    params: "undisclosed", quant: null, context: 128000,
  },
];

export const TASKS = [
  { name: "order-extraction", metric: "json_fields", fields: ["sku", "quantity"], min_score: 0.8, min_samples: 100, dataset: "orders.jsonl", items: 200, system: "Extract the SKU and quantity from the customer's order as JSON." },
  { name: "ticket-routing", metric: "exact_match", fields: [], min_score: 0.85, min_samples: 100, dataset: "tickets-test.jsonl", items: 200, system: "Route the ticket to one queue code: BILLING-L1, FIN-ESC, LOGI-TRACK, LOGI-CLAIMS, PLAT-API, ACCT-SEC, SALES-NEW, GEN-INFO." },
];

export const POLICY_CLASSES: Record<string, ("owned" | "confidential" | "external")[]> = {
  public: ["owned", "confidential", "external"],
  confidential: ["owned", "confidential"],
  restricted: ["owned"],
};

export const DEPLOYMENTS: Deployments = {
  current: {
    orders: { alias: "orders", model: "qwen-0.5b", task: "order-extraction", seq: 4, recorded_at: LEDGER[3].recorded_at },
    tickets: { alias: "tickets", model: "qwen-0.5b-tickets", task: "ticket-routing", seq: 10, recorded_at: LEDGER[9].recorded_at },
  },
  history: [LEDGER[9], LEDGER[3]],
};

export const POLICY: PolicyStatus = {
  policy_sha256: fakeDigest("policy-2"),
  approved: true,
  approval_seq: 8,
  signed_by: "Dana Okafor",
  reason: null,
  changes: [],
};

export const POLICY_TOML = `# intelos.toml  (demo workspace: Northwind Freight)
[[providers]]
name = "workstation"
base_url = "http://10.0.4.21:8081/v1"   # llama.cpp on tower
location = "owned"

[[providers]]
name = "rack-gpu"
base_url = "http://10.0.4.30:8000/v1"   # vLLM on rack-02
location = "owned"

[[providers]]
name = "eu-confidential"
base_url = "https://inference.example-confidential.eu/v1"
location = "confidential"
api_key_env = "CONF_API_KEY"

[[providers]]
name = "frontier-api"
base_url = "https://api.openai.com/v1"
location = "external"
api_key_env = "OPENAI_API_KEY"
cost_per_1k_input = 0.00015
cost_per_1k_output = 0.0006

[[models]]
name = "qwen-0.5b"
provider = "workstation"
upstream = "qwen2.5-0.5b-instruct"
weights = "models/qwen2.5-0.5b-instruct-q4_k_m.gguf"
sha256 = "${fakeDigest("qwen-0.5b")}"
license = "apache-2.0"

[[models]]
name = "qwen-0.5b-tickets"
provider = "workstation"
base = "qwen-0.5b"
sha256 = "${fakeDigest("qwen-0.5b-tickets")}"
license = "apache-2.0"

[[tasks]]
name = "order-extraction"
dataset = "orders.jsonl"
metric = "json_fields"
fields = ["sku", "quantity"]
min_score = 0.80
min_samples = 100

[[tasks]]
name = "ticket-routing"
dataset = "tickets-test.jsonl"
metric = "exact_match"
min_score = 0.85
min_samples = 100

[policy]
default_class = "confidential"   # a request without a class is treated as confidential
prefer = "cost"
require_evaluation = true

[policy.classes]
public = ["owned", "confidential", "external"]
confidential = ["owned", "confidential"]
restricted = ["owned"]

[gateway]
listen = "10.0.4.10:8787"
token_env = "INTELOS_GATEWAY_TOKEN"
`;

/* ─────────────────────────── Usage ─────────────────────────── */

export const USAGE: Usage = {
  requests: 184_220,
  by_decision: { routed: 181_904, refused: 2_316 },
  by_location: { owned: 152_480, confidential: 21_310, external: 8_114 },
  by_class: { public: 14_002, confidential: 139_870, restricted: 30_348 },
  by_model: { "qwen-0.5b": 98_120, "qwen-0.5b-tickets": 46_210, "llama-3.1-8b": 8_150, "mistral-small-conf": 21_310, "frontier-mini": 8_114 },
  owned_share: 152_480 / 181_904,
  usd: 412.37,
  usd_unknown_requests: 0,
};

/** Daily series for the last 30 days (demo). */
export const USAGE_DAILY = (() => {
  const r = prng(7);
  return Array.from({ length: 30 }, (_, i) => {
    const day = new Date(Date.parse("2026-11-14T00:00:00Z") + i * 86_400_000).toISOString().slice(0, 10);
    const weekday = new Date(day).getUTCDay();
    const base = weekday === 0 || weekday === 6 ? 2600 : 7100;
    const total = Math.round(base * (0.85 + r() * 0.3) * (1 + i * 0.012));
    const ownedShare = Math.min(0.9, 0.52 + i * 0.012 + r() * 0.03);
    const owned = Math.round(total * ownedShare);
    const confidential = Math.round((total - owned) * 0.68);
    const external = total - owned - confidential;
    const refused = Math.round(total * (0.008 + r() * 0.01));
    return { day, requests: total + refused, routed: total, refused, owned, confidential, external, usd: null };
  });
})();

/* ─────────────────────────── ComputeMesh ─────────────────────────── */

export const WORKERS: WorkerView[] = [
  {
    id: 1, addr: "10.0.4.21:51022", busy_slots: 4, reserved_mem_mb: 18_432, running: 2, completed: 1_284, failed: 6, connected_secs: 86_400 * 3 + 3_600 * 5,
    info: { name: "tower", os: "linux", arch: "x86_64", cpus: 16, slots: 6, mem_mb: 65_536, tags: ["gpu", "cuda", "inference"], features: ["artifacts", "gpus", "dependencies"],
      gpus: [{ index: 0, name: "NVIDIA GeForce RTX 4090", vram_mb: 24_564, kind: "cuda" }] },
    busy_gpus: [0], token: { id: 3, name: "tower" },
  },
  {
    id: 2, addr: "10.0.4.30:40118", busy_slots: 12, reserved_mem_mb: 96_000, running: 6, completed: 4_102, failed: 11, connected_secs: 86_400 * 12,
    info: { name: "rack-02", os: "linux", arch: "x86_64", cpus: 64, slots: 32, mem_mb: 262_144, tags: ["gpu", "cuda", "datacenter"], features: ["artifacts", "gpus", "dependencies"],
      gpus: [
        { index: 0, name: "NVIDIA A100-SXM4-80GB", vram_mb: 81_920, kind: "cuda" },
        { index: 1, name: "NVIDIA A100-SXM4-80GB", vram_mb: 81_920, kind: "cuda" },
      ] },
    busy_gpus: [0], token: { id: 4, name: "rack-02" },
  },
  {
    id: 4, addr: "10.0.6.14:62210", busy_slots: 0, reserved_mem_mb: 0, running: 0, completed: 377, failed: 0, connected_secs: 3_600 * 7,
    info: { name: "mac-mini", os: "macos", arch: "aarch64", cpus: 12, slots: 8, mem_mb: 32_768, tags: ["metal"], features: ["artifacts", "gpus"],
      gpus: [{ index: 0, name: "Apple M2 Pro", vram_mb: 0, kind: "metal" }] },
    token: { id: 5, name: "design-studio" },
  },
  {
    id: 5, addr: "10.0.6.31:58840", busy_slots: 3, reserved_mem_mb: 4_096, running: 3, completed: 911, failed: 2, connected_secs: 3_600 * 2 + 600,
    info: { name: "laptop-sr", os: "macos", arch: "aarch64", cpus: 10, slots: 4, mem_mb: 16_384, tags: ["cpu"], features: ["artifacts"] },
    token: { id: 1, name: "shared" },
  },
];

export const JOBS: (JobView & { command: string; submitted: string })[] = [
  { id: 21, name: "lora-support-v3", command: "python finetune.py --base models/qwen2.5-0.5b-instruct --data {inputs}/support.jsonl", submitted: ago(52), total: 1, pending: 0, running: 1, succeeded: 0, failed: 0, cancelled: 0, elapsed_ms: 52 * 60_000, finished: false, no_eligible_worker: false, durable: true, blocked_reasons: [] },
  { id: 20, name: "eval-shards", command: "intelos __eval-shard --task ticket-routing --model qwen-0.5b-tickets --shard {i} --of 4", submitted: ago(38), total: 4, pending: 0, running: 2, succeeded: 2, failed: 0, cancelled: 0, elapsed_ms: 38 * 60_000, finished: false, no_eligible_worker: false, durable: true, blocked_reasons: [] },
  { id: 19, name: "embed-docs", command: "python embed.py --shard {i}", submitted: ago(30), total: 40, pending: 40, running: 0, succeeded: 0, failed: 0, cancelled: 0, elapsed_ms: 30 * 60_000, finished: false, no_eligible_worker: true, durable: true, blocked_reasons: ["needs 2 gpus with 40000 MiB VRAM: no connected worker has them"] },
  { id: 18, name: "contact-sheet", command: "python contact_sheet.py --from {inputs}", submitted: ago(26), total: 1, pending: 1, running: 0, succeeded: 0, failed: 0, cancelled: 0, elapsed_ms: 26 * 60_000, finished: false, no_eligible_worker: false, durable: true, blocked_reasons: ["waiting for job 17 (297/300 tasks done)"], depends_on: [17] },
  { id: 17, name: "nightly-render", command: "blender -b scene.blend -f {i}", submitted: ago(60 * 21), total: 300, pending: 0, running: 0, succeeded: 297, failed: 3, cancelled: 0, elapsed_ms: 2_940_000, finished: true, no_eligible_worker: false, durable: true, blocked_reasons: [] },
  { id: 16, name: "monte-carlo-pi", command: "python pi.py --seed {i} --samples 10000000", submitted: ago(60 * 30), total: 64, pending: 0, running: 0, succeeded: 64, failed: 0, cancelled: 0, elapsed_ms: 188_000, finished: true, no_eligible_worker: false, durable: true, blocked_reasons: [] },
  { id: 15, name: "encode", command: "ffmpeg -i clips/{i}.mov -c:v libx265 out/{i}.mp4", submitted: ago(60 * 50), total: 24, pending: 0, running: 0, succeeded: 20, failed: 0, cancelled: 4, elapsed_ms: 640_000, finished: true, no_eligible_worker: false, durable: true, blocked_reasons: [], cancel_reason: undefined },
  { id: 14, name: "eval-shards", command: "intelos __eval-shard --task order-extraction --model llama-3.1-8b --shard {i} --of 4", submitted: ago(60 * 24 * 4 + 7), total: 4, pending: 0, running: 0, succeeded: 4, failed: 0, cancelled: 0, elapsed_ms: 412_000, finished: true, no_eligible_worker: false, durable: true, blocked_reasons: [] },
];

export function jobTasks(job: JobView): TaskView[] {
  // Show up to 60 tasks with the job's status mix scaled to fit.
  const r = prng(job.id * 97);
  const workers = ["tower", "rack-02", "laptop-sr", "mac-mini"];
  const n = Math.min(job.total, 60);
  const scale = n / job.total;
  const count = (x: number) => (x > 0 ? Math.max(1, Math.round(x * scale)) : 0);
  const plan: TaskView["status"][] = [
    ...Array(count(job.failed)).fill("Failed"),
    ...Array(count(job.running)).fill("Running"),
    ...Array(count(job.pending)).fill("Pending"),
    ...Array(count(job.cancelled)).fill("Cancelled"),
  ];
  const statuses: TaskView["status"][] = Array(n).fill("Succeeded");
  // failures scattered, the rest at the tail in queue order
  let tail = n - 1;
  for (const s of plan.slice().reverse()) {
    if (s === "Failed") continue;
    statuses[tail--] = s;
  }
  plan.filter((s) => s === "Failed").forEach((_, k) => {
    statuses[Math.min(tail, 7 + k * 13)] = "Failed";
  });
  return statuses.map((status, i) => {
    const done = status === "Succeeded" || status === "Failed";
    return {
      slot: i,
      index: i + 1,
      status,
      attempts: status === "Failed" ? 3 : 1,
      worker: status === "Pending" ? undefined : workers[Math.floor(r() * workers.length)],
      last: done
        ? status === "Failed"
          ? { exit_code: 1, duration_ms: 9_400, stdout_tail: "Fra:182 Mem:2210.4M | Synchronizing object | Cube.004", stderr_tail: "Error: CUDA out of memory. Tried to allocate 1.20 GiB" }
          : { exit_code: 0, duration_ms: Math.round(2_000 + r() * 18_000), stdout_tail: `task ${i + 1} done`, stderr_tail: "" }
        : undefined,
    };
  });
}

/* ─────────────────────────── NeuralSurgeon ─────────────────────────── */

function curve(seed: number, steps: number, start: number, end: number, noise: number, every = 1) {
  const r = prng(seed);
  const s: number[] = [], v: number[] = [];
  for (let i = 0; i < steps; i += every) {
    const t = i / Math.max(1, steps - 1);
    const base = end + (start - end) * Math.exp(-4.2 * t);
    s.push(i);
    v.push(+(base * (1 + (r() - 0.5) * noise)).toFixed(4));
  }
  return { steps: s, values: v };
}

export const NS_RUNS: NsRunDetail[] = [
  {
    id: "lora-support-v3", name: "lora-support-v3", steps: 140, created: ago(52), status: "running", counts: { error: 0, warning: 0, info: 1 }, parent: "lora-support-v2",
    model: "Qwen2ForCausalLM", num_params: 494_032_768, optimizer: "AdamW", profile: "light", duration_s: 52 * 60,
    findings: [{ id: "lr_warmup:global:0", detector: "lr_warmup", severity: "info", title: "No learning-rate warmup", summary: "The learning rate starts at its peak value (2e-4). Short warmups often stabilise early LoRA steps.", step: 0, location: "optimizer", causes: ["scheduler not configured"], fixes: ["Add 10–20 warmup steps"], confidence: "medium" }],
    scalars: { loss: curve(31, 140, 2.9, 0.52, 0.12), "eval/loss": curve(32, 140, 2.7, 0.61, 0.04, 25), grad_norm: curve(33, 140, 4.2, 0.9, 0.35), lr: { steps: [0, 140], values: [0.0002, 0.0002] } },
    tune: { base_id: "bm_7f31c0", dataset_id: "ds_support_0412", train_rows: 2_400, trainable_params: 540_672 },
  },
  {
    id: "lora-tickets-v2", name: "lora-tickets-v2", steps: 20, created: ago(60 * 24 * 3.5 + 20), status: "ok", counts: { error: 0, warning: 0, info: 0 }, parent: "lora-tickets",
    model: "Qwen2ForCausalLM", num_params: 494_032_768, optimizer: "AdamW", profile: "light", duration_s: 172,
    findings: [],
    scalars: { loss: curve(21, 20, 1.1, 0.71, 0.1), "eval/loss": curve(22, 20, 1.05, 0.83, 0.03, 10), grad_norm: curve(23, 20, 2.1, 1.3, 0.3) },
    tune: { base_id: "bm_7f31c0", dataset_id: "ds_tickets_0801", train_rows: 800, trainable_params: 540_672 },
  },
  {
    id: "lora-tickets", name: "lora-tickets", steps: 100, created: ago(60 * 24 * 5.2 + 14), status: "ok", counts: { error: 0, warning: 1, info: 0 }, parent: null,
    model: "Qwen2ForCausalLM", num_params: 494_032_768, optimizer: "AdamW", profile: "light", duration_s: 14 * 60,
    findings: [{ id: "ignored_labels:labels:0", detector: "ignored_labels", severity: "warning", title: "96% of the target labels are ignore_index (-100)", summary: "Almost every label position is masked. A masking bug often looks like this; deliberate answer-only loss does too.", step: 0, location: "labels", causes: ["answer-only loss on short targets", "a collator that masks the whole sequence"], fixes: ["Check that unmasked labels equal the answer plus EOS", "Count labelled tokens per sequence"], confidence: "high" }],
    scalars: { loss: curve(11, 100, 3.4, 0.21, 0.14), "eval/loss": curve(12, 100, 3.1, 0.3, 0.04, 25), grad_norm: curve(13, 100, 6.2, 0.6, 0.4) },
    tune: { base_id: "bm_7f31c0", dataset_id: "ds_tickets_0801", train_rows: 800, trainable_params: 540_672 },
  },
  {
    id: "mlp-classifier/run-2", name: "mlp-classifier", steps: 100, created: "2026-12-08T15:44:12Z", status: "ok", counts: { error: 0, warning: 1, info: 0 }, parent: null,
    model: "Sequential", num_params: 1_218, optimizer: "SGD", profile: "standard", duration_s: 3.1,
    findings: [{ id: "eval_mode_during_training:model:0", detector: "eval_mode_during_training", severity: "warning", title: "Optimizer steps run while the model is in eval mode", summary: "model.eval() was called and never undone, so dropout and batch-norm behave as in inference while weights update.", step: 0, location: "model", causes: ["model.eval() before the training loop"], fixes: ["Call model.train() before each training epoch"], confidence: "high" }],
    scalars: { loss: curve(1, 100, 1.4, 0.9, 0.08), grad_norm: curve(2, 100, 1.0, 0.7, 0.2) },
  },
  {
    id: "mlp-classifier/run-10", name: "mlp-classifier", steps: 100, created: "2026-12-08T15:45:30Z", status: "ok", counts: { error: 0, warning: 0, info: 0 }, parent: "mlp-classifier/run-2",
    model: "Sequential", num_params: 1_218, optimizer: "SGD", profile: "standard", duration_s: 2.9,
    findings: [],
    scalars: { loss: curve(3, 100, 1.4, 0.18, 0.08), grad_norm: curve(4, 100, 1.1, 0.25, 0.2) },
  },
  {
    id: "zoo/exploding_lr", name: "exploding_lr", steps: 60, created: ago(60 * 24 * 9), status: "error", counts: { error: 2, warning: 1, info: 0 }, parent: null,
    model: "TinyTransformer", num_params: 3_240_000, optimizer: "Adam", profile: "standard", duration_s: 41,
    findings: [
      { id: "nonfinite_loss:loss:47", detector: "nonfinite_loss", severity: "error", title: "Loss became NaN at step 47", summary: "The first non-finite value appeared in the loss; gradients overflowed two steps earlier.", step: 47, location: "loss", causes: ["learning rate 3e-1 is too high for Adam"], fixes: ["Lower the learning rate to 3e-4", "Clip gradients at 1.0"], confidence: "high" },
      { id: "grad_explosion:blocks.3.attn:45", detector: "grad_explosion", severity: "error", title: "Gradient norm grew 1,800× in 5 steps", summary: "blocks.3.attn.qkv started the blow-up.", step: 45, location: "blocks.3.attn.qkv", causes: ["learning rate"], fixes: ["Clip gradients"], confidence: "high" },
      { id: "update_ratio:global:20", detector: "update_ratio", severity: "warning", title: "Updates are 12% of weight magnitude", summary: "Healthy runs sit near 0.1%.", step: 20, location: "global", causes: ["learning rate"], fixes: ["Lower the learning rate"], confidence: "medium" },
    ],
    scalars: { loss: { steps: Array.from({ length: 47 }, (_, i) => i), values: Array.from({ length: 47 }, (_, i) => +(2.4 - i * 0.02 + (i > 38 ? (i - 38) ** 2 * 0.12 : 0)).toFixed(3)) }, grad_norm: { steps: Array.from({ length: 47 }, (_, i) => i), values: Array.from({ length: 47 }, (_, i) => +(1.2 * 1.17 ** i).toFixed(2)) } },
  },
];

export const NS_ADAPTERS: NsAdapter[] = [
  { id: "ad_91c4e2", name: "tickets", version: 1, parent: null, base_id: "bm_7f31c0", task: "ticket-routing", dataset_id: "ds_tickets_0801", ok: true, trainable_params: 540_672, metrics: { steps: 100, train_loss: 0.21, eval_loss: 0.3, best_eval_loss: 0.29, best_eval_step: 75 }, findings: [{ detector: "ignored_labels", severity: "warning", title: "96% of the target labels are ignore_index (-100)", step: 0 }] },
  { id: "ad_d07a13", name: "tickets", version: 2, parent: "ad_91c4e2", base_id: "bm_7f31c0", task: "ticket-routing", dataset_id: "ds_tickets_0801", ok: true, trainable_params: 540_672, metrics: { steps: 20, train_loss: 0.71, eval_loss: 0.83, best_eval_loss: 0.83, best_eval_step: 20 }, findings: [] },
  { id: "ad_5be0f8", name: "support-bot", version: 2, parent: null, base_id: "bm_7f31c0", task: "support-replies", dataset_id: "ds_support_0412", ok: true, trainable_params: 540_672, metrics: { steps: 300, train_loss: 0.48, eval_loss: 0.64, best_eval_loss: 0.62, best_eval_step: 250 }, findings: [] },
];

/* ─────────────────────────── CodeProof ─────────────────────────── */

export const CP_REPORTS: CpReport[] = [
  {
    id: "cp-demo-auth", schema_version: "0.8.0", tool_version: "0.13.0", project_name: "demo-auth", generated_at: LEDGER[1].recorded_at, git_commit: "9b1e44c07a2f",
    verdict: "fail", trust_score: 5, files_scanned: 6, test_cases_found: 5, authenticity: "ed25519_signed_sha256", signature_key_id: "3c9e1d0a5b7f2e64", execution_mode: "isolated",
    mutation: { tested: 6, killed: 3, survived: 3, timeouts: 0 },
    requirements: [
      { id: "AUTH-01", title: "Passwords are hashed with a slow KDF", criticality: "critical", status: "verified", evidence_level: "confirmed", matched_tests: ["hashes_password_with_argon2"], surviving_mutants: 0, reasons: [] },
      { id: "AUTH-02", title: "Sessions expire after 30 minutes idle", criticality: "high", status: "weak", evidence_level: "traced", matched_tests: ["session_expires"], surviving_mutants: 2, reasons: ["CP004 tautological assertion in tests/session.rs:18", "2 mutants survived in src/session.rs"] },
      { id: "AUTH-03", title: "Lock the account after 5 failed logins", criticality: "high", status: "verified", evidence_level: "tested", matched_tests: ["locks_after_five_failures"], surviving_mutants: 0, reasons: [] },
      { id: "AUTH-04", title: "Reset tokens are single use", criticality: "high", status: "not_tested", evidence_level: "none", matched_tests: [], surviving_mutants: 0, reasons: ["no test tagged @req(AUTH-04)"] },
      { id: "BOOK-01", title: "Concurrent booking prevention", criticality: "high", status: "failed", evidence_level: "none", matched_tests: ["prevents_double_booking"], surviving_mutants: 1, reasons: ["CP001 placeholder in src/booking.rs:3"] },
    ],
    findings: [
      { kind: "placeholder_impl", rule: "CP001", severity: "critical", confidence: "high", file: "src/booking.rs", line: 3, message: "todo!() in production path reserve_slot" },
      { kind: "tautological_assertion", rule: "CP004", severity: "high", confidence: "high", file: "tests/session.rs", line: 18, message: "assert!(true) cannot fail" },
      { kind: "assertionless_test", rule: "CP003", severity: "medium", confidence: "high", file: "tests/booking.rs", line: 9, message: "test prevents_double_booking makes no assertions" },
      { kind: "swallowed_error", rule: "CP005", severity: "medium", confidence: "medium", file: "src/session.rs", line: 41, message: "Result discarded with let _ =" },
      { kind: "hardcoded_secret", rule: "CP007", severity: "high", confidence: "medium", file: "src/config.rs", line: 12, message: "string literal resembles a signing secret" },
      { kind: "weak_oracle", rule: "CP015", severity: "low", confidence: "medium", file: "tests/auth.rs", line: 33, message: "assertion checks only is_ok()" },
    ],
    limitations: ["Mutation testing sampled 6 of 25 eligible mutants.", "Coverage was not collected."],
  },
  {
    id: "cp-billing", schema_version: "0.8.0", tool_version: "0.13.0", project_name: "billing-service", generated_at: LEDGER[15].recorded_at, git_commit: "f03c19a8be51",
    verdict: "pass", trust_score: 91, files_scanned: 48, test_cases_found: 212, authenticity: "ed25519_signed_sha256", signature_key_id: "3c9e1d0a5b7f2e64", execution_mode: "isolated",
    mutation: { tested: 25, killed: 23, survived: 1, timeouts: 1 },
    requirements: ["Invoices total to the cent", "Refunds over €200 need FIN-ESC approval", "Idempotent payment capture", "Currency conversion uses the daily ECB rate", "VAT by destination country", "Credit notes reference an invoice", "No PAN stored at rest"].map((t, i) => ({ id: `BILL-0${i + 1}`, title: t, criticality: i === 6 ? "critical" as const : "high" as const, status: "verified" as const, evidence_level: i < 4 ? "confirmed" as const : "tested" as const, matched_tests: [`bill_${i + 1}_case`], surviving_mutants: i === 3 ? 1 : 0, reasons: [] })),
    findings: [],
    limitations: ["Contracts ran against a local SQLite database, not production."],
  },
  {
    id: "cp-order-api", schema_version: "0.8.0", tool_version: "0.13.0", project_name: "order-api", generated_at: LEDGER[16].recorded_at, git_commit: "2e54d04a02d1",
    verdict: "pass", trust_score: 78, files_scanned: 22, test_cases_found: 64, authenticity: "unsigned_sha256_integrity_only", signature_key_id: null, execution_mode: "trusted_local",
    mutation: null,
    requirements: ["Orders validate SKU format", "Quantity is a positive integer", "Rate limit per API key", "Restricted fields are never logged"].map((t, i) => ({ id: `ORD-0${i + 1}`, title: t, criticality: "high" as const, status: "verified" as const, evidence_level: "tested" as const, matched_tests: [`ord_${i + 1}`], surviving_mutants: 0, reasons: [] })),
    findings: [{ kind: "excessive_mocking", rule: "CP008", severity: "low", confidence: "medium", file: "tests/rate_limit.rs", line: 4, message: "7 of 9 collaborators mocked" }],
    limitations: ["Unsigned: integrity only.", "No mutation testing."],
  },
];

/* ─────────────────────────── AegisQ ─────────────────────────── */

const aq = (
  i: number, asset_type: AqFinding["asset_type"], name: string | null, family: string, bits: number | null, level: number | null, status: AqFinding["assessment"]["status"],
  usage: AqFinding["usage"], path: string, line: number | null, detector: string, priority: AqFinding["assessment"]["priority"], score: number, scope: string,
  evidence: string, recommendation: string, exposure: AqFinding["assessment"]["exposure"] = null,
): AqFinding => ({
  fingerprint: fakeDigest(`aq-${i}`).slice(0, 16), asset_type,
  algorithm: name ? { name, family, classical_bits: bits, nist_quantum_level: level, status } : null,
  usage, location: { path, line }, evidence, detector, confidence: "high",
  assessment: { priority, score, status, scope, exposure, recommendation },
});

export const AQ_FINDINGS: AqFinding[] = [
  aq(1, "key-material", "RSA-2048", "rsa", 112, null, "quantum-vulnerable", "authentication", "deploy/keys/payments-signing.pem", 1, "pem.private-key", "critical", 100, "Payment authorisation", "unencrypted RSA private key committed to the repository", "Remove the key from the repository, rotate it and load it from the secret manager."),
  aq(2, "algorithm", "MD5", "md5", 0, null, "classically-broken", "integrity", "legacy/recon/checksum.py", 22, "py.hashlib", "critical", 96, "Archive protection", "hashlib.md5(record).hexdigest()", "Replace with SHA-256 or SHA-3-256."),
  aq(3, "algorithm", "3DES", "triple-des", 80, null, "classically-broken", "data-encryption", "services/cards/legacy_vault.java", 118, "java.cipher", "critical", 94, "Payment authorisation", 'Cipher.getInstance("DESede/CBC/PKCS5Padding")', "Migrate to AES-256-GCM."),
  aq(4, "algorithm", "AES-ECB", "aes", 128, 1, "classically-broken", "data-encryption", "services/export/encrypt.go", 57, "go.crypto", "critical", 91, "Archive protection", "cipher.NewECBEncrypter", "Use AES-GCM with unique nonces."),
  aq(5, "algorithm", "ECDH-P256", "ecdh", 128, null, "quantum-vulnerable", "key-establishment", "infra/nginx/edge.conf", 14, "config.tls.groups", "high", 82, "Customer channel", "ssl_ecdh_curve prime256v1", "Offer X25519MLKEM768 first and keep X25519 as fallback.", { horizon: "confidentiality", horizon_years: 37, probability: 0.61 }),
  aq(6, "algorithm", "RSA-3072", "rsa", 128, null, "quantum-vulnerable", "data-encryption", "services/archive/wrap_keys.py", 88, "py.cryptography", "high", 79, "Archive protection", "rsa.generate_private_key(key_size=3072)", "Plan ML-KEM-768 key wrapping; 30-year data lifetime exceeds the exposure horizon.", { horizon: "confidentiality", horizon_years: 33, probability: 0.58 }),
  aq(7, "certificate", "RSA-2048", "rsa", 112, null, "quantum-vulnerable", "authentication", "certs/api.northwind.example.pem", null, "x509.certificate", "high", 74, "Customer channel", "CN=api.northwind.example, expires 2027-09-01", "Track hybrid certificate support in your CA; renew with ECDSA-P256 meanwhile.", { horizon: "authentication", horizon_years: 3, probability: 0.04 }),
  aq(8, "algorithm", "ECDSA-secp256k1", "ecdsa", 128, null, "quantum-vulnerable", "transaction-signing", "contracts/Settlement.sol", 61, "sol.ecrecover", "high", 72, "Payment authorisation", "ecrecover(digest, v, r, s)", "Document migration path; signature validity is long-lived.", { horizon: "non-repudiation", horizon_years: 15, probability: 0.21 }),
  aq(9, "algorithm", "SHA-1", "sha1", 63, null, "classically-broken", "integrity", "services/webhooks/verify.ts", 30, "ts.crypto", "high", 70, "Customer channel", 'createHmac("sha1", secret)', "HMAC-SHA-1 still resists forgery, but migrate to HMAC-SHA-256 with the next key rotation."),
  aq(10, "protocol", null, "other", null, null, "quantum-vulnerable", "key-establishment", "infra/haproxy/internal.cfg", 8, "config.tls.groups", "high", 68, "Internal services", "ssl-default-bind-curves X25519:P-256 (no hybrid group offered)", "Enable X25519MLKEM768 once the HAProxy build links a supporting OpenSSL."),
  aq(11, "algorithm", "FFDH-2048", "dh", 112, null, "quantum-vulnerable", "key-establishment", "infra/openvpn/server.conf", 19, "config.vpn", "medium", 55, "Internal services", "dh dh2048.pem", "Move to ECDHE now, hybrid KEM when supported."),
  aq(12, "algorithm", "Ed25519", "ed-dsa", 128, null, "quantum-vulnerable", "code-or-document-signing", ".github/workflows/release.yml", 44, "config.signing", "medium", 51, "Root of trust", "cosign sign --key ed25519", "Plan ML-DSA-65 dual signing for release artefacts.", { horizon: "authentication", horizon_years: 7, probability: 0.09 }),
  aq(13, "library", null, "other", null, null, "unknown", "unknown", "services/pq-lab/requirements.txt", 3, "manifest.dependency", "low", 22, "Research", "liboqs-python 0.10.0 (marked experimental by its authors)", "Pin and review before production use."),
  aq(14, "algorithm", "AES-128-GCM", "aes", 128, 1, "reduced-margin", "data-encryption", "services/cache/session.go", 12, "go.crypto", "low", 18, "Customer channel", "aes.NewCipher(key[:16])", "Acceptable today; prefer AES-256-GCM for long-lived data."),
  aq(15, "algorithm", "X25519MLKEM768", "hybrid-kem", 128, 3, "hybrid", "key-establishment", "infra/nginx/edge.conf", 15, "config.tls.groups", "info", 4, "Customer channel", "ssl_ecdh_curve X25519MLKEM768:X25519", "No action: hybrid key exchange is offered."),
  aq(16, "algorithm", "ML-KEM-768", "ml-kem", null, 3, "quantum-resistant", "key-establishment", "services/pq-lab/kem.go", 9, "go.mlkem", "info", 2, "Research", "mlkem.GenerateKey768()", "No action."),
  aq(17, "algorithm", "AES-256-GCM", "aes", 256, 5, "quantum-resistant", "data-encryption", "services/archive/seal.py", 40, "py.cryptography", "info", 1, "Archive protection", "AESGCM(key_256)", "No action."),
];

export const AQ_REPORT: AqReport = {
  tool: "aegisq",
  version: "1.0.0-rc.1",
  generated: LEDGER[18].recorded_at,
  subject: "core-banking-sim",
  assumptions: { data_lifetime_years: 10, migration_years: 5, crqc_cdf_is_illustrative_default: true },
  summary: {
    total: 61,
    by_priority: { critical: 10, high: 17, medium: 6, low: 14, info: 14 },
    by_status: { "quantum-vulnerable": 32, "quantum-resistant": 10, "classically-broken": 9, "hybrid-pq": 4, "reduced-margin": 3, unknown: 3 },
    by_asset: { algorithm: 45, certificate: 3, protocol: 4, "key-material": 3, library: 6 },
    action_required: 33,
    pq_safe: 14,
  },
  findings: AQ_FINDINGS,
  warnings: ["The CRQC arrival curve is the illustrative default. Set your own with -c before using these priorities for planning."],
};

export const AQ_PROBES: AqProbeResult[] = [
  { target: "api.northwind.example:443", outcome: "ok", protocol: "TLSv1.3", negotiated_group: "X25519MLKEM768", offered_groups: ["X25519MLKEM768", "X25519", "secp256r1"], cipher_suite: "TLS_AES_256_GCM_SHA384", certificate: { subject: "CN=api.northwind.example", issuer: "CN=Example Issuing CA R3", not_after: "2027-09-01", public_key: "RSA-2048", signature_algorithm: "sha256WithRSAEncryption" }, notes: ["certificate recorded as presented; the probe does not validate trust"] },
  { target: "portal.northwind.example:443", outcome: "ok", protocol: "TLSv1.3", negotiated_group: "X25519MLKEM768", offered_groups: ["X25519MLKEM768", "SecP256r1MLKEM768", "X25519"], cipher_suite: "TLS_AES_128_GCM_SHA256", certificate: { subject: "CN=portal.northwind.example", issuer: "CN=Example Issuing CA R3", not_after: "2027-03-15", public_key: "ECDSA-P256", signature_algorithm: "ecdsa-with-SHA256" }, notes: ["certificate recorded as presented; the probe does not validate trust"] },
  { target: "gateway.internal:8787", outcome: "ok", protocol: "TLSv1.3", negotiated_group: "X25519MLKEM768", offered_groups: ["X25519MLKEM768", "X25519"], cipher_suite: "TLS_CHACHA20_POLY1305_SHA256", certificate: { subject: "CN=gateway.internal", issuer: "CN=Northwind Internal CA", not_after: "2027-01-30", public_key: "ECDSA-P256", signature_algorithm: "ecdsa-with-SHA256" }, notes: ["certificate recorded as presented; the probe does not validate trust"] },
  { target: "legacy-sftp.internal:22", outcome: "ok", protocol: "SSH", negotiated_group: "curve25519-sha256", offered_groups: ["curve25519-sha256", "diffie-hellman-group14-sha256"], cipher_suite: null, certificate: null, notes: ["server does not offer sntrup761x25519-sha512 or mlkem768x25519-sha256"] },
];

export const AQ_POLICY: { pack: string; passed: boolean; entries: AqPolicyEntry[] } = {
  pack: "nist-ir-8547 (UNREVIEWED policy pack)",
  passed: false,
  entries: [
    { state: "violation", rule_id: "aegisq.private-key", severity: "critical", description: "Private key material in the repository (built-in; cannot be waived)", deadline: null, asset: "RSA-2048 private key", path: "deploy/keys/payments-signing.pem" },
    { state: "violation", rule_id: "nist-ir-8547.deprecated-2030", severity: "medium", description: "112-bit classical security deprecated after 2030", deadline: "2030-12-31", asset: "RSA-2048 certificate", path: "certs/api.northwind.example.pem" },
    { state: "pending", rule_id: "nist-ir-8547.disallowed-2035", severity: "high", description: "Quantum-vulnerable key establishment disallowed after 2035", deadline: "2035-12-31", asset: "ECDH-P256", path: "infra/nginx/edge.conf" },
    { state: "pending", rule_id: "nist-ir-8547.disallowed-2035", severity: "high", description: "Quantum-vulnerable key establishment disallowed after 2035", deadline: "2035-12-31", asset: "FFDH-2048", path: "infra/openvpn/server.conf" },
    { state: "waived", rule_id: "nist-ir-8547.disallowed-2035", severity: "high", description: "Quantum-vulnerable signatures disallowed after 2035", deadline: "2035-12-31", asset: "ECDSA-secp256k1", path: "contracts/Settlement.sol" },
  ],
};

/* ──────────────── Agents, knowledge, workflows (design-only) ──────────────── */

export const AGENTS: AgentDef[] = [
  { id: "ag-triage", name: "Ticket triage", purpose: "Routes inbound support tickets to one of 8 queues and drafts a first reply.", model_alias: "tickets", data_class: "confidential",
    tools: [{ name: "helpdesk.read_ticket", kind: "read", approval: "none" }, { name: "helpdesk.set_queue", kind: "write", approval: "none" }, { name: "helpdesk.post_reply", kind: "write", approval: "human" }],
    knowledge: ["kb-policies", "kb-tickets"], contract: { id: "ticket-triage", status: null, seq: null }, runs_7d: 9_412 },
  { id: "ag-orders", name: "Order intake", purpose: "Reads purchase emails, extracts SKU and quantity, and creates draft orders.", model_alias: "orders", data_class: "restricted",
    tools: [{ name: "mail.read", kind: "read", approval: "none" }, { name: "erp.create_draft_order", kind: "write", approval: "none" }, { name: "erp.confirm_order", kind: "write", approval: "human" }],
    knowledge: ["kb-catalog"], contract: { id: "order-intake", status: null, seq: null }, runs_7d: 3_870 },
  { id: "ag-refunds", name: "Refund assistant", purpose: "Prepares refund decisions; anything ≥ €200 escalates to finance.", model_alias: "auto", data_class: "restricted",
    tools: [{ name: "billing.lookup_invoice", kind: "read", approval: "none" }, { name: "billing.issue_refund", kind: "write", approval: "human" }, { name: "web.search", kind: "external", approval: "human" }],
    knowledge: ["kb-policies"], contract: { id: "refund-assistant", status: null, seq: null }, runs_7d: 0 },
];

export const KNOWLEDGE: KnowledgeSource[] = [
  { id: "kb-policies", name: "Customer policies", kind: "documents", data_class: "confidential", items: 214, digest: fakeDigest("kb-policies"), synced_at: ago(60 * 5), used_by: ["ag-triage", "ag-refunds"] },
  { id: "kb-tickets", name: "Resolved tickets (2025–2026)", kind: "tickets", data_class: "restricted", items: 48_120, digest: fakeDigest("kb-tickets"), synced_at: ago(60 * 26), used_by: ["ag-triage"] },
  { id: "kb-catalog", name: "Product catalogue", kind: "database", data_class: "confidential", items: 12_904, digest: fakeDigest("kb-catalog"), synced_at: ago(35), used_by: ["ag-orders"] },
  { id: "kb-eng", name: "Engineering wiki", kind: "wiki", data_class: "confidential", items: 1_377, digest: fakeDigest("kb-eng"), synced_at: ago(60 * 24 * 2), used_by: [] },
];

export const WORKFLOWS: WorkflowDef[] = [
  {
    id: "wf-refund", name: "Refund request", trigger: "New ticket in queue BILLING-L1 or FIN-ESC",
    steps: [
      { id: "t", label: "Ticket arrives", kind: "trigger" },
      { id: "c", label: "Classify (tickets)", kind: "model", ref: "tickets" },
      { id: "a", label: "Refund assistant", kind: "agent", ref: "ag-refunds" },
      { id: "g", label: "Amount ≥ €200?", kind: "gate" },
      { id: "h", label: "Finance approval", kind: "human" },
      { id: "r", label: "Issue refund", kind: "action" },
    ],
    edges: [["t", "c"], ["c", "a"], ["a", "g"], ["g", "h"], ["g", "r"], ["h", "r"]],
  },
];
