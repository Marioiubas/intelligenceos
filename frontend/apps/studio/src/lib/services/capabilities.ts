/**
 * The capability register: for every feature in the Studio, what backs it
 * today. This is the single source for maturity badges, unavailable states
 * and the "Mock vs live" report (/capabilities). Update it when an engine
 * ships the interface a row is waiting for.
 *
 *   live          A real engine output can drive this in live mode today.
 *   bridge        The engine has the data but no network interface; the
 *                 Studio reads it through a local bridge (CLI or file).
 *   experimental  Implemented in the engine but labelled experimental there.
 *   design-only   Designed in the Studio; no engine implementation exists.
 *   review-gated  Designed, and additionally blocked on an independent human
 *                 review gate. Never shown as operational.
 */
export type Maturity = "live" | "bridge" | "experimental" | "design-only" | "review-gated";

export type Engine = "intelos" | "computemesh" | "neuralsurgeon" | "codeproof" | "aegisq" | "sandbox" | "chronos";

export interface Capability {
  id: string;
  label: string;
  engine: Engine;
  maturity: Maturity;
  /** What it is built on, or what it is waiting for. One sentence. */
  basis: string;
  /** Review gate or engine roadmap item that blocks it, if any. */
  blockedBy?: string;
  route: string;
}

export const ENGINE_LABEL: Record<Engine, string> = {
  intelos: "Studio (IntelligenceOS)",
  computemesh: "ComputeMesh",
  neuralsurgeon: "NeuralSurgeon",
  codeproof: "CodeProof",
  aegisq: "AegisQ",
  sandbox: "Sandbox",
  chronos: "Chronos",
};

export const ENGINE_VERSION: Record<Engine, string> = {
  intelos: "0.1.0",
  computemesh: "1.2.1",
  neuralsurgeon: "0.1.0.dev0",
  codeproof: "0.32.0",
  aegisq: "1.0.0-rc.1",
  sandbox: "0.1.0",
  chronos: "0.1.0",
};

export const CAPABILITIES: Capability[] = [
  // Intelligence OS control plane
  { id: "posture", label: "Evidence posture", engine: "intelos", maturity: "live", route: "/", basis: "intelos api GET /api/v1/status, or the CLI bridge: intelos status --format json" },
  { id: "ledger", label: "Evidence ledger and chain verification", engine: "intelos", maturity: "live", route: "/ledger", basis: "intelos api GET /api/v1/records, /records/{seq}, /verify, or the CLI bridge: intelos log / show / verify --format json" },
  { id: "models", label: "Model registry with weight pins", engine: "intelos", maturity: "live", route: "/models", basis: "intelos api GET /api/v1/models (no weight hashing), or the CLI bridge: intelos models --format json" },
  { id: "register-model", label: "Register a model", engine: "intelos", maturity: "bridge", route: "/models", basis: "Writes a [[models]] entry to intelos.toml, then needs policy approval", blockedBy: "The control API deliberately does not expose registration or approval; the Studio generates the TOML for an operator to apply and approve" },
  { id: "route", label: "Routing explanation", engine: "intelos", maturity: "live", route: "/playground", basis: "intelos api GET /api/v1/route, or the CLI bridge: intelos route --format json" },
  { id: "playground", label: "Model playground through the gateway", engine: "intelos", maturity: "live", route: "/playground", basis: "intelos serve: POST /v1/chat/completions (needs INTELOS_GATEWAY_URL)" },
  { id: "deployments", label: "Evidence-gated deployments", engine: "intelos", maturity: "live", route: "/models", basis: "intelos api GET /api/v1/deployments, or the CLI bridge: intelos deployments --format json" },
  { id: "deploy", label: "Deploy and roll back an alias", engine: "intelos", maturity: "live", route: "/models", basis: "intelos api POST /api/v1/deployments and /api/v1/deployments/{alias}/rollback (needs INTELOS_API_URL and INTELOS_API_TOKEN; same evidence gates as the CLI). With the CLI bridge or writes disabled, the Studio generates the command instead. Verified against a real intelos api on 14 Dec 2026 (synthetic workspace)" },
  { id: "policy", label: "Signed routing policy", engine: "intelos", maturity: "live", route: "/policy", basis: "intelos api GET /api/v1/policy, or the CLI bridge: intelos policy status --format json" },
  { id: "usage", label: "Usage and owned share", engine: "intelos", maturity: "live", route: "/economics", basis: "intelos api GET /api/v1/usage, or the CLI bridge: intelos usage --format json" },
  { id: "usage-daily", label: "Requests per day", engine: "intelos", maturity: "live", route: "/economics", basis: "by_day in intelos api GET /api/v1/usage (owned versus elsewhere, refused). The CLI bridge has no per-day series, so the chart is unavailable there. Verified against a real intelos api on 14 Dec 2026 (synthetic workspace)" },
  { id: "economics", label: "Cost model and routing optimisation", engine: "intelos", maturity: "design-only", route: "/economics", basis: "Needs per-task frontier comparison runs (ROADMAP next #1)" },
  { id: "agent-contracts", label: "Agent contract evidence", engine: "intelos", maturity: "live", route: "/agents", basis: "intelos agent check records agent_contract evidence (INTEGRATION_SPEC §7.2); the Studio reads it through intelos api GET /api/v1/records?kind=agent_contract, or the CLI bridge: intelos log --kind agent_contract --format json. Checks recorded traces only; there is no harness that records them yet. On PR #8 (unmerged) until it is merged" },
  { id: "agents", label: "Agent Studio", engine: "intelos", maturity: "design-only", route: "/agents", basis: "Agent definitions, tools and knowledge are designed here; no agent runtime exists" },
  { id: "knowledge", label: "Knowledge Engine", engine: "intelos", maturity: "design-only", route: "/knowledge", basis: "No retrieval component exists in any repository yet" },
  { id: "workflows", label: "Workflow Engine", engine: "intelos", maturity: "design-only", route: "/workflows", basis: "Planned after agents; no runtime exists" },
  { id: "developer", label: "API keys and SDK", engine: "intelos", maturity: "design-only", route: "/developer", basis: "Gateway token is one env var today; scoped keys are not implemented" },
  { id: "org", label: "Organization, members and SSO", engine: "intelos", maturity: "design-only", route: "/settings", basis: "Team features wait for the pilot (ROADMAP next #5)" },

  // ComputeMesh
  { id: "mesh-workers", label: "Worker inventory", engine: "computemesh", maturity: "design-only", route: "/infrastructure", basis: "The Studio shows demonstration data only. cmesh status --json (computemesh.cli/v1) exists on the unmerged pivot/services branch (ComputeMesh draft PR #8); the released 1.2.1 has no JSON output", blockedBy: "ComputeMesh PR #8 merged and released, then a Studio reader" },
  { id: "mesh-jobs", label: "Jobs and tasks", engine: "computemesh", maturity: "bridge", route: "/infrastructure", basis: "Mesh outcomes reach the live ledger via intelos mesh and intelos eval --mesh. The Studio does not read cmesh job --json, which exists only on the unmerged pivot/services branch (computemesh.cli/v1)" },
  { id: "mesh-telemetry", label: "GPU utilisation, VRAM and temperature", engine: "computemesh", maturity: "design-only", route: "/infrastructure", basis: "Not collected by workers", blockedBy: "ComputeMesh roadmap: worker telemetry" },
  { id: "mesh-connect", label: "Connect a computer", engine: "computemesh", maturity: "bridge", route: "/infrastructure/connect", basis: "The Studio generates the cmesh worker -c … -f … -t … command for the new machine; no engine response confirms the join" },

  // NeuralSurgeon
  { id: "ns-runs", label: "Training runs and findings", engine: "neuralsurgeon", maturity: "live", route: "/training", basis: "neuralsurgeon open: GET /api/runs, /api/run (needs NEURALSURGEON_URL), or runs ingested into the ledger" },
  { id: "ns-adapters", label: "Adapters and lineage", engine: "neuralsurgeon", maturity: "bridge", route: "/training", basis: "neuralsurgeon tune list adapters --json; not served over HTTP or read by the Studio yet" },
  { id: "ns-submit", label: "Start or cancel a fine-tune", engine: "neuralsurgeon", maturity: "design-only", route: "/training", basis: "Training job API (T8) is deferred until IntelligenceOS defines it", blockedBy: "NeuralSurgeon T8" },
  { id: "ns-surgery", label: "Live surgery on a running job", engine: "neuralsurgeon", maturity: "experimental", route: "/training", basis: "POST /api/surgery exists and is marked experimental" },

  // CodeProof
  { id: "cp-reports", label: "Verification reports", engine: "codeproof", maturity: "live", route: "/evaluations", basis: "report.json via the ledger (intelos ingest codeproof) or CODEPROOF_REPORT" },
  { id: "cp-signatures", label: "Signed report checks", engine: "codeproof", maturity: "live", route: "/evaluations", basis: "check-proof result recorded with each ingest" },
  { id: "cp-agent", label: "Agent contract checks", engine: "codeproof", maturity: "experimental", route: "/agents", basis: "codeproof eval agent exists; its output is not ingested yet. intelos agent check implements the same contract kinds natively" },

  // Sandbox (agent egress and credential broker). Evidence only: the Studio
  // never sees a credential value, a request or response body, or tool
  // arguments, and it cannot widen or approve anything.
  { id: "sb-sessions", label: "Sandboxed sessions, denials and tool calls", engine: "sandbox", maturity: "bridge", route: "/ledger?source=sandbox", basis: "intelos sandbox imports broker evidence (broker.evidence/v1) into the ledger: per session, decision counts by reason, hosts, MCP tools, approvals and exec outcomes; unverified audit chains are inconclusive" },
  { id: "sb-credentials", label: "Credential metadata", engine: "sandbox", maturity: "bridge", route: "/ledger?source=sandbox", basis: "Credential names and use counts per session from broker evidence; values stay in the broker and never reach the Studio" },
  { id: "sb-host", label: "Broker host, sandbox layers and enforced limits", engine: "sandbox", maturity: "bridge", route: "/ledger?source=sandbox", basis: "broker capabilities --json via intelos sandbox; limits the broker does not enforce (for example GPUs, process counts, memory on macOS) are recorded as unsupported" },
  { id: "sb-approve", label: "Approve a pending tool call", engine: "sandbox", maturity: "design-only", route: "/ledger?source=sandbox", basis: "Per-call approvals are granted at the broker (its own approval flow); the Studio only shows requested and granted counts", blockedBy: "No Studio write path to the broker; adding one needs its own security review" },
  { id: "sb-live", label: "Live session stream", engine: "sandbox", maturity: "design-only", route: "/ledger?source=sandbox", basis: "Evidence is imported on demand by intelos sandbox; the broker has no push or HTTP API" },

  // Chronos (Rehearsal; research maturity). Deterministic simulations of a
  // model in logical time: simulated results, never observations of a
  // deployed system. They count in their own posture group and never decide
  // the operational verdict (contracts/chronos/simulation-evidence/1).
  { id: "rh-evidence", label: "Simulation evidence and its own verdict", engine: "chronos", maturity: "live", route: "/ledger?source=chronos", basis: "chronos envelope writes chronos.simulation-evidence/1 envelopes; intelos ingest envelope records them, and posture (GET /api/v1/status) reports them in groups.simulation, apart from the operational verdict" },
  { id: "rh-gate", label: "Gate a release on simulation regressions", engine: "chronos", maturity: "live", route: "/ledger?source=chronos", basis: "intelos gate -r chronos or -r chronos/simulation:MODEL/NAME; a gate without requirements uses operational evidence only" },
  { id: "rh-run", label: "Simulation run: invariants, violations and replay command", engine: "chronos", maturity: "bridge", route: "/ledger?source=chronos", basis: "Chronos scenario bundles (manifest, trace, invariant report) on disk; not read by the Studio yet, which shows the envelope's summary from the ledger", blockedBy: "Reliability Studio views and a bundle store: their own reviewed milestone" },
  { id: "rh-timeline", label: "Simulation timeline in logical ticks", engine: "chronos", maturity: "bridge", route: "/ledger?source=chronos", basis: "The bundle's trace (JSON lines, logical ticks only, never wall time); not read by the Studio yet", blockedBy: "Reliability Studio views and a bundle store: their own reviewed milestone" },
  { id: "rh-topology", label: "Simulated topology and fault map", engine: "chronos", maturity: "bridge", route: "/ledger?source=chronos", basis: "Nodes, links and faults from the bundle's trace and scenario file; not read by the Studio yet", blockedBy: "Reliability Studio views and a bundle store: their own reviewed milestone" },
  { id: "rh-exploration", label: "Fault-space exploration results", engine: "chronos", maturity: "bridge", route: "/ledger?source=chronos", basis: "chronos explore bundles (runs and cells tables); the info record and its cells are in the ledger, the tables are not read by the Studio yet", blockedBy: "Reliability Studio views and a bundle store: their own reviewed milestone" },
  { id: "rh-minimization", label: "Counterexample minimization", engine: "chronos", maturity: "bridge", route: "/ledger?source=chronos", basis: "chronos minimize bundles (steps table, minimized scenario); the info record is in the ledger, the steps are not read by the Studio yet", blockedBy: "Reliability Studio views and a bundle store: their own reviewed milestone" },
  { id: "rh-replay", label: "Replay a run in the browser", engine: "chronos", maturity: "design-only", route: "/ledger?source=chronos", basis: "Replay is chronos replay on the command line; the Studio runs nothing and has no replay view" },
  { id: "rh-editor", label: "Scenario editor", engine: "chronos", maturity: "design-only", route: "/ledger?source=chronos", basis: "Scenarios are chronos-scenario/1 files written by hand; no editor exists" },

  // AegisQ
  { id: "aq-inventory", label: "Cryptographic inventory (CBOM)", engine: "aegisq", maturity: "bridge", route: "/security", basis: "aegisq scan -f json, read from AEGISQ_REPORT; no API. Starting inventory to verify, not an audit" },
  { id: "aq-probe", label: "TLS and SSH key-exchange probe", engine: "aegisq", maturity: "bridge", route: "/security", basis: "aegisq probe --allow-list; certificates recorded, not trust-validated. Not read by the Studio yet" },
  { id: "aq-policy", label: "Migration policy check", engine: "aegisq", maturity: "bridge", route: "/security", basis: "aegisq policy check -f json; policy packs are UNREVIEWED. Not read by the Studio yet" },
  { id: "aq-data-policy", label: "Data-policy engine (lint, resolve, test)", engine: "aegisq", maturity: "experimental", route: "/security", basis: "aegisq policy lint/resolve/test, data policy schema v2, behind the experimental-data-policy feature on dev/2.x (1.1.0-dev) only; UNREVIEWED; not read by the Studio", blockedBy: "AegisQ G-SEC review; P0a/P0b before any gateway use" },
  { id: "aq-aibom", label: "AI bill of materials (scan --ai)", engine: "aegisq", maturity: "experimental", route: "/security", basis: "aegisq scan --ai behind the experimental-ai feature on dev/2.x only; not read by the Studio", blockedBy: "AegisQ G-SEC review" },
  { id: "aq-attest", label: "Signed scan reports (attest, verify)", engine: "aegisq", maturity: "review-gated", route: "/security", basis: "aegisq attest/verify behind experimental-signing; G-CRYPTO review requested changes (AQ-11, AQ-12)", blockedBy: "G-CRYPTO" },
  { id: "aq-gateway", label: "Privacy gateway (egress, DLP, pseudonymisation)", engine: "aegisq", maturity: "review-gated", route: "/security/gateway", basis: "Design only (privacy-architecture.md, pseudonymization-dlp.md); no code", blockedBy: "P0a human review of the threat model and designs; P0b independent implementation review; G-CRYPTO for pseudonymisation" },
  { id: "aq-ledger", label: "Signed audit ledger", engine: "aegisq", maturity: "review-gated", route: "/security/audit", basis: "Design only (vault-and-ledger.md, part 2); no code", blockedBy: "P0a design review, then G-CRYPTO independent cryptographic review of tags, chaining and signed checkpoints" },
  { id: "aq-vault", label: "Vault and key management", engine: "aegisq", maturity: "review-gated", route: "/vault", basis: "Design only (vault-and-ledger.md, part 1); no code", blockedBy: "P0a design review, P0b implementation review and G-CRYPTO for envelope encryption and key release" },
];

export const capability = (id: string): Capability => {
  const c = CAPABILITIES.find((c) => c.id === id);
  if (!c) throw new Error(`unknown capability ${id}`);
  return c;
};

export const MATURITY_LABEL: Record<Maturity, string> = {
  live: "Live",
  bridge: "Via bridge",
  experimental: "Experimental",
  "design-only": "Design only",
  "review-gated": "Review-gated",
};

export const MATURITY_HELP: Record<Maturity, string> = {
  live: "Backed by a real engine output in live mode.",
  bridge: "The engine produces this, but only through its CLI or files, not an API. Where the Studio reads it, it does so through its server-side bridge; where it does not yet, live mode says unavailable.",
  experimental: "Implemented in the engine and labelled experimental there.",
  "design-only": "Designed here. No engine implements it yet; everything shown is demonstration data.",
  "review-gated": "Designed, and blocked on an independent human review. Not operational, and never presented as a protection.",
};
