/**
 * Live adapter. Talks only to the Studio's own /api/live bridge, parses
 * engine output with the Zod schemas, and reports "unavailable" (never a
 * fabricated value) when an engine is not connected or has no interface.
 */
import { z } from "zod";
import { AGENT_CONTRACT_KIND, latestAgentContracts } from "./agent-contracts";
import type { Engine } from "./capabilities";
import { STUDIO_WRITE_HEADER, type BackendInfo, type ChatResult, type LedgerQuery, type Sourced, type StudioApi, type UsageDay, type WriteResult } from "./contract";
import {
  Deployments, LedgerRecord, ModelEntry, NsRunSummary, PolicyStatus, Posture, RouteDecision, Usage, VerifyResult,
  type AgentContractEvidence, type AqFinding, type AqReport, type CpReport, type NsRunDetail,
} from "./schemas";

type BridgeResponse =
  | { ok: true; data: unknown; via?: "api" | "cli"; path?: string | null }
  | { ok: false; unavailable: boolean; error: string };

const now = () => new Date().toISOString();

function unavailable<T>(engine: Engine, note: string): Sourced<T> {
  return { data: null, source: "unavailable", engine, note, fetchedAt: now() };
}

async function call(path: string, init?: RequestInit): Promise<BridgeResponse> {
  const res = await fetch(`/api/live/${path}`, { cache: "no-store", ...init });
  return res.json();
}

async function read<T>(engine: Engine, path: string, parse: (raw: unknown) => T, note: string): Promise<Sourced<T>> {
  const r = await call(path);
  if (!r.ok) {
    if (r.unavailable) return unavailable(engine, r.error);
    throw new Error(r.error);
  }
  // Provenance: which backend answered. The control API path, or the CLI command.
  const via = r.via === "api" ? `intelos api: GET ${r.path ?? "/api/v1"}` : note;
  return { data: parse(r.data), source: "live", engine, note: via, fetchedAt: now() };
}

async function write(path: string, body: unknown): Promise<WriteResult> {
  const res = await fetch(`/api/live/${path}`, {
    method: "POST",
    cache: "no-store",
    headers: { "content-type": "application/json", [STUDIO_WRITE_HEADER]: "1" },
    body: JSON.stringify(body),
  });
  const r = (await res.json().catch(() => ({ ok: false, unavailable: false, error: `The Studio server answered ${res.status} without JSON.` }))) as
    | { ok: true; data: WriteResult }
    | { ok: false; unavailable: boolean; error: string };
  if (!r.ok) throw new Error(r.error);
  return r.data;
}

/* ───── normalizers: engine-native JSON → Studio view models ───── */

/* eslint-disable @typescript-eslint/no-explicit-any */
function normalizeCodeproof(raw: any): CpReport[] {
  const list = Array.isArray(raw) ? raw : [raw];
  return list.map((r: any, i: number) => ({
    id: `cp-live-${i}`,
    schema_version: r.schema_version ?? "?",
    tool_version: r.tool_version ?? r.codeproof_version ?? "?",
    project_name: r.project_name ?? r.subject?.name ?? "unknown",
    generated_at: r.generated_at ?? now(),
    git_commit: r.git_commit ?? null,
    verdict: r.verdict === "pass" || r.verdict === "fail" ? r.verdict : "inconclusive",
    trust_score: Number(r.trust_score ?? 0),
    files_scanned: Number(r.files_scanned ?? 0),
    test_cases_found: Number(r.test_cases_found ?? 0),
    authenticity: r.manifest?.authenticity ?? (r.signature ? "ed25519_signed_sha256" : "unsigned_sha256_integrity_only"),
    signature_key_id: r.signature?.key_id ?? null,
    execution_mode: r.manifest?.environment?.execution_mode ?? "static_only",
    mutation: r.mutation ? { tested: r.mutation.tested, killed: r.mutation.killed, survived: r.mutation.survived, timeouts: r.mutation.timeouts } : null,
    requirements: (r.requirements ?? []).map((q: any) => ({
      id: q.id, title: q.title ?? q.id, criticality: q.criticality ?? "medium", status: q.status ?? "inconclusive",
      evidence_level: q.evidence_level ?? "none", matched_tests: q.matched_tests ?? [], surviving_mutants: q.surviving_mutants ?? 0, reasons: q.reasons ?? [],
    })),
    findings: (r.findings ?? []).map((f: any) => ({
      kind: f.kind, rule: f.rule ?? f.code ?? f.kind, severity: f.severity, confidence: f.confidence ?? "medium", file: f.file ?? "", line: f.line ?? 0, message: f.message ?? "",
    })),
    limitations: r.limitations ?? [],
    checks: r.checks,
  }));
}

function normalizeAegisq(raw: any): AqReport {
  // AegisQ raises schema_version when a field is renamed or removed: refuse
  // what this page was not written for instead of showing back-filled values.
  if (raw?.tool !== "aegisq" || raw.schema_version !== "1") {
    throw new Error(`Not an AegisQ report this Studio can read: tool ${JSON.stringify(raw?.tool)}, schema_version ${JSON.stringify(raw?.schema_version)} (it reads schema_version "1").`);
  }
  // Without this, a scan that left files out looks like a complete one.
  const incomplete = raw.coverage?.complete === false ? ["This scan is incomplete: having no finding says nothing about what was left out. See coverage in the report."] : [];
  return {
    tool: "aegisq",
    version: raw.version ?? "?",
    generated: raw.generated ?? now(),
    subject: raw.subject ?? "unknown",
    assumptions: raw.assumptions ?? { data_lifetime_years: 0, migration_years: 0, crqc_cdf_is_illustrative_default: true },
    summary: raw.summary,
    warnings: [...incomplete, ...(raw.warnings ?? [])],
    findings: (raw.findings ?? []).map(
      (f: any): AqFinding => ({
        fingerprint: f.fingerprint,
        asset_type: f.asset?.type ?? f.asset_type ?? "algorithm",
        algorithm: f.algorithm
          ? { name: f.algorithm.name, family: f.algorithm.family, classical_bits: f.algorithm.classical_bits ?? null, nist_quantum_level: f.algorithm.nist_quantum_level ?? null, status: f.algorithm.status }
          : null,
        usage: f.usage ?? "unknown",
        location: f.location ?? { path: "", line: null },
        evidence: f.evidence ?? "",
        detector: f.detector ?? "",
        confidence: f.confidence ?? "medium",
        assessment: f.assessment,
      }),
    ),
  };
}

function normalizeNsRun(raw: any): NsRunDetail {
  const m = raw.meta ?? {};
  const counts = { error: 0, warning: 0, info: 0 };
  for (const f of raw.findings ?? []) counts[f.severity as keyof typeof counts]++;
  return {
    id: raw.id ?? m.id ?? raw.path ?? "run",
    name: m.name ?? "run",
    steps: m.steps ?? 0,
    created: m.created ?? now(),
    status: m.status ?? "ok",
    counts,
    parent: raw.parent ?? null,
    model: m.model ?? "?",
    num_params: m.num_params ?? 0,
    optimizer: m.optimizer ?? "?",
    profile: m.profile ?? "standard",
    duration_s: m.duration_s ?? 0,
    findings: (raw.findings ?? []).map((f: any) => ({
      id: f.id, detector: f.detector, severity: f.severity, title: f.title, summary: f.summary ?? "", step: f.step ?? null,
      location: f.location ?? null, causes: f.causes ?? [], fixes: f.fixes ?? [], confidence: f.confidence ?? null,
    })),
    scalars: raw.scalars ?? {},
    tune: m.tune,
  };
}
/* eslint-enable @typescript-eslint/no-explicit-any */

/* ───── the adapter ───── */

const qs = (o: Record<string, string | number | undefined | null>) =>
  new URLSearchParams(Object.entries(o).filter(([, v]) => v != null && v !== "").map(([k, v]) => [k, String(v)])).toString();

export const liveApi: StudioApi = {
  posture: () => read("intelos", "intelos/status", (d) => Posture.parse(d), "intelos status"),
  ledger: (q?: LedgerQuery) =>
    read("intelos", `intelos/log?${qs({ limit: q?.limit ?? 500, source: q?.source, subject: q?.subject, kind: q?.kind, status: q?.status })}`, (d) => z.array(LedgerRecord).parse(d), "intelos log"),
  record: (seq) => read("intelos", `intelos/show?seq=${seq}`, (d) => LedgerRecord.parse(d), `intelos show ${seq}`),
  verify: () => read("intelos", "intelos/verify", (d) => VerifyResult.parse(d), "intelos verify"),
  models: () => read("intelos", "intelos/models", (d) => z.array(ModelEntry).parse(d), "intelos models"),
  deployments: () => read("intelos", "intelos/deployments", (d) => Deployments.parse(d), "intelos deployments"),
  usage: () => read("intelos", "intelos/usage", (d) => Usage.parse(d), "intelos usage"),
  usageDaily: async () => {
    const u = await liveApi.usage();
    if (u.source !== "live" || !u.data) return { ...u, data: null } as Sourced<UsageDay[]>;
    if (!u.data.by_day) {
      return unavailable(
        "intelos",
        "Live mode is reading through the CLI bridge, and `intelos usage` reports totals only. Set INTELOS_API_URL on the Studio server to a running `intelos api`, whose usage report includes a per-day series.",
      );
    }
    const rows: UsageDay[] = u.data.by_day.map((d) => ({ day: d.day, requests: d.requests, routed: d.routed, refused: d.refused, owned: d.owned, usd: d.usd }));
    return { data: rows, source: "live", engine: "intelos", note: `${u.note} (by_day)`, fetchedAt: u.fetchedAt };
  },
  policyFile: () => read("intelos", "policy-file", (d) => z.string().parse(d), "intelos.toml"),
  route: (req) => read("intelos", `intelos/route?${qs({ task: req.task, data_class: req.data_class, model: req.model })}`, (d) => RouteDecision.parse(d), "intelos route"),
  policy: () => read("intelos", "intelos/policy-status", (d) => PolicyStatus.parse(d), "intelos policy status"),
  chat: async (req) => {
    const r = await call("gateway/chat", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ model: req.model || "auto", messages: req.messages, data_class: req.data_class, task: req.task }),
    });
    if (!r.ok) {
      if (r.unavailable) return unavailable<ChatResult>("intelos", r.error);
      throw new Error(r.error);
    }
    /* eslint-disable-next-line @typescript-eslint/no-explicit-any */
    const { status, json, ms, model, location } = r.data as { status: number; json: any; ms: number; model: string | null; location: string | null };
    if (status === 403) {
      return {
        data: { ok: false, content: null, model: null, location: null, data_class: req.data_class ?? null, latency_ms: ms, refusal: { message: json?.error?.message ?? "policy_denied" } },
        source: "live", engine: "intelos", note: "intelos serve", fetchedAt: now(),
      };
    }
    if (status >= 400) throw new Error(json?.error?.message ?? `gateway answered ${status}`);
    return {
      data: {
        ok: true,
        content: json?.choices?.[0]?.message?.content ?? "",
        model: model ?? json?.model ?? null,
        location,
        data_class: req.data_class ?? null,
        latency_ms: ms,
        usage: json?.usage,
      },
      source: "live", engine: "intelos", note: "intelos serve", fetchedAt: now(),
    };
  },

  backend: () => read("intelos", "backend", (d) => d as BackendInfo, "Studio server configuration"),
  deploy: (req) => write("control/deployments", { alias: req.alias, model: req.model, ...(req.task ? { task: req.task } : {}) }),
  rollback: (alias) => write(`control/deployments/${encodeURIComponent(alias)}/rollback`, {}),

  meshStatus: async () =>
    unavailable("computemesh", "ComputeMesh has no status API yet (TLS admin protocol only). Mesh job outcomes still appear in the ledger as kind mesh_job."),
  meshJob: async () => unavailable("computemesh", "ComputeMesh job detail needs `cmesh job --json` behind a bridge, which is not wired yet."),

  nsRuns: () => read("neuralsurgeon", "ns/runs", (d) => z.array(NsRunSummary).parse(d), "neuralsurgeon /api/runs"),
  nsRun: (id) => read("neuralsurgeon", `ns/run?${qs({ id })}`, (d) => normalizeNsRun({ id, ...(d as object) }), "neuralsurgeon /api/run"),
  nsAdapters: async () => unavailable("neuralsurgeon", "Adapters are listed by `neuralsurgeon tune list adapters --json`, which is not served over HTTP."),

  cpReports: () => read("codeproof", "report/codeproof", normalizeCodeproof, "CODEPROOF_REPORT"),

  aqReport: () => read("aegisq", "report/aegisq", normalizeAegisq, "AEGISQ_REPORT"),
  aqProbes: async () => unavailable("aegisq", "Probe results are read from `aegisq probe -f json` output; no probe file is configured."),
  aqPolicy: async () => unavailable("aegisq", "Policy results are read from `aegisq policy check -f json` output; no policy file is configured."),

  agentContracts: async () => {
    const [records, posture] = await Promise.all([liveApi.ledger({ kind: AGENT_CONTRACT_KIND, limit: 5000 }), liveApi.posture()]);
    if (records.source !== "live" || !records.data) return { ...records, data: null } as Sourced<AgentContractEvidence[]>;
    const data = latestAgentContracts(records.data, posture.source === "live" ? posture.data : null);
    return { data, source: "live", engine: "intelos", note: `${records.note} (kind ${AGENT_CONTRACT_KIND})`, fetchedAt: records.fetchedAt };
  },
  agents: async () => unavailable("intelos", "Agent Studio is design-only: no agent runtime exists yet."),
  knowledge: async () => unavailable("intelos", "The Knowledge Engine is design-only: no retrieval component exists yet."),
  workflows: async () => unavailable("intelos", "The Workflow Engine is design-only: no workflow runtime exists yet."),
};
