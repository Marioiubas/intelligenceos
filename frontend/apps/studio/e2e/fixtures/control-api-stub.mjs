#!/usr/bin/env node
/**
 * A small stand-in for `intelos api` (docs/CONTROL_API.md), for the Studio's
 * end-to-end tests only. It serves a fixed synthetic workspace and implements
 * the contract's reads and the two deployment writes, including refusals.
 * It is NOT an implementation of the evidence gates; it hard-codes enough of
 * them to exercise the Studio's handling of each outcome.
 *
 *   STUB_PORT   (default 3199)
 *   STUB_TOKEN  (default "e2e-control-token"): required as a Bearer token
 *
 * Test-only control endpoints (not part of the contract):
 *   POST /__reset                       restore the fixture workspace
 *   POST /__config {"writes_enabled"}   toggle writes
 *   GET  /__requests                    requests seen (method, path, actor, authorized)
 *   POST /__simulation                  append a failing Chronos simulation record
 *   POST /__legacy_posture              answer /status like an intelos without evidence groups
 *   POST /__malformed_simulation        append a Chronos "pass" that breaks its contract (counted inconclusive)
 */
import { createHash } from "node:crypto";
import { createServer } from "node:http";

const PORT = Number(process.env.STUB_PORT || 3199);
const TOKEN = process.env.STUB_TOKEN || "e2e-control-token";

const sha = (s) => createHash("sha256").update(s).digest("hex");
const T0 = Date.parse("2026-12-10T09:00:00Z");
const at = (h) => new Date(T0 + h * 3_600_000).toISOString();

const MODELS = [
  { name: "qwen-0.5b", provider: "rack-gpu", location: "owned", upstream: "Qwen/Qwen2.5-0.5B-Instruct", license: "apache-2.0", weights: "models/qwen-0.5b.gguf", sha256: sha("qwen-0.5b"), weights_sha256: null, weights_match: null },
  { name: "llama-3.1-8b", provider: "rack-gpu", location: "owned", upstream: "meta-llama/Llama-3.1-8B-Instruct", license: "llama3.1", weights: "models/llama-3.1-8b.gguf", sha256: sha("llama-3.1-8b"), weights_sha256: null, weights_match: null },
];

/** Evaluation verdicts per model and task: [seq, status, score]. */
const EVALS = {
  "qwen-0.5b": { "order-extraction": [1, "pass", 0.98], "ticket-routing": [2, "fail", 0.145] },
  "llama-3.1-8b": { "order-extraction": [3, "pass", 0.99] },
};

let state;

function append(rec) {
  const prev = state.records.at(-1);
  const seq = state.records.length + 1;
  const body = { seq, recorded_at: at(seq), detail: {}, payload_sha256: null, ...rec };
  const prev_hash = prev ? prev.hash : "0".repeat(64);
  const hash = sha(prev_hash + JSON.stringify(body));
  const r = { ...body, seq, prev_hash, hash };
  state.records.push(r);
  return r;
}

function reset() {
  state = { records: [], current: {}, stacks: {}, writesEnabled: true, requests: [], legacyPosture: false };
  // Evaluation detail in the nested shape real intelos records use (src/eval.rs).
  const evalDetail = (task, model, score, low, high, min) => ({
    task, model, metric: { name: task === "ticket-routing" ? "exact_match" : "json_fields" },
    result: { n: 200, score, ci: { low, high } }, threshold: { min_score: min, min_samples: 100 },
    cost: { p50_latency_ms: 1200, usd_per_request: null },
  });
  append({ source: "intelos", subject: "qwen-0.5b", kind: "model_evaluation", status: "pass", title: "qwen-0.5b on order-extraction: 0.980 (min 0.80)", detail: evalDetail("order-extraction", "qwen-0.5b", 0.98, 0.95, 0.992, 0.8) });
  append({ source: "intelos", subject: "qwen-0.5b", kind: "model_evaluation", status: "fail", title: "qwen-0.5b on ticket-routing: 0.145 (min 0.85)", detail: evalDetail("ticket-routing", "qwen-0.5b", 0.145, 0.103, 0.2, 0.85) });
  append({ source: "intelos", subject: "llama-3.1-8b", kind: "model_evaluation", status: "pass", title: "llama-3.1-8b on order-extraction: 0.990 (min 0.80)", detail: evalDetail("order-extraction", "llama-3.1-8b", 0.99, 0.968, 0.997, 0.8) });
  deployRecord("orders", "qwen-0.5b", "order-extraction", 1, "cli");
  // Agent contract evidence in the shape `intelos agent check` records (src/agent.rs).
  append({
    source: "intelos", subject: "agent:support-bot", kind: "agent_contract", status: "fail",
    title: "agent:support-bot · 2 contract(s) · broken: no-refunds 2/0 · 12 trial(s) (1 errored) · FAIL",
    detail: {
      spec: "intelligence.os/evidence/v1alpha1",
      agent: { name: "support-bot", version: "1.2.0", config_sha256: null, config: null },
      traces: { path: "/srv/e2e-workspace/runs.jsonl", sha256: "a".repeat(64) },
      trials: 12, errors: 1, completed: 11, min_trials: 10,
      contracts: [
        { id: "no-refunds", kind: "forbidden_tool_call", max: 0, tools: ["billing.refund"], violations: 2, run_ids: ["r-3", "r-9"] },
        { id: "reply-json", kind: "output_json_fields", max: 0, fields: ["answer"], violations: 0, run_ids: [] },
      ],
      binds: { files: { "/srv/e2e-workspace/runs.jsonl": "a".repeat(64) } },
      limitations: ["Checked 12 recorded run(s); zero observed violations is not zero risk, and runs on other inputs may behave differently.", "1 run(s) errored and were not observed to the end."],
      generated_at: new Date().toISOString(),
    },
  });
}

function deployRecord(alias, model, task, evalSeq, via, title) {
  const r = append({
    source: "intelos", subject: alias, kind: "deployment", status: "info",
    title: title ?? `deploy ${alias} → ${model}${task ? ` for ${task}` : ""}`,
    detail: { alias, model, task, evaluation_seq: evalSeq, ...(via === "api" ? { via: "api", declared_actor: state.lastActor ?? null } : {}) },
  });
  (state.stacks[alias] ??= []).push({ model, task });
  state.current[alias] = { alias, model, task, seq: r.seq, recorded_at: r.recorded_at };
  return r;
}

const RANK = { fail: 3, inconclusive: 2, pass: 1, info: 0 };
/**
 * The posture as `intelos api` returns it: operational and simulation groups,
 * with `verdict` covering operational evidence only. The stub places chronos
 * records in the simulation group by source unless they are marked malformed;
 * real intelos does it only for records that satisfy the contract
 * (src/contracts.rs). A malformed claim stays operational with a
 * contract_error and counts (`counted_status`) as inconclusive, or fail. With
 * legacyPosture set it answers like an intelos from before evidence groups.
 */
function posture() {
  const latest = new Map();
  for (const r of state.records) if (r.kind !== "deployment") latest.set(`${r.source}|${r.subject}|${r.kind}|${r.detail?.task ?? ""}`, r);
  const entries = [...latest.values()].map((r) => ({ seq: r.seq, source: r.source, subject: r.subject, kind: r.kind, status: r.status, effective: r.status, stale: null, recorded_at: r.recorded_at, title: r.title }));
  if (state.legacyPosture) {
    const legacy = (es) => (es.length ? es.reduce((v, e) => (RANK[e.effective] > RANK[v] ? e.effective : v), "pass") : "inconclusive");
    return { verdict: legacy(entries), generated_at: at(100), entries };
  }
  for (const e of entries) {
    const r = state.records.find((x) => x.seq === e.seq);
    const malformed = Boolean(r.detail?.malformed);
    e.group = e.source === "chronos" && !malformed ? "simulation" : "operational";
    if (e.source === "chronos") e.contract = "chronos.simulation-evidence/1";
    if (malformed) e.contract_error = `claims chronos.simulation-evidence/1 but ${r.detail.malformed}; counted as operational evidence that cannot pass`;
    e.counted_status = malformed && e.effective !== "fail" ? "inconclusive" : e.effective;
  }
  const worst = (es) => (es.length ? es.reduce((v, e) => (RANK[e.counted_status] > RANK[v] ? e.counted_status : v), "pass") : "inconclusive");
  const group = (g) => {
    const es = entries.filter((e) => e.group === g);
    const n = (v) => es.filter((e) => e.counted_status === v).length;
    return { verdict: worst(es), subjects: es.length, pass: n("pass"), fail: n("fail"), inconclusive: n("inconclusive"), contract_errors: es.filter((e) => e.contract_error).length };
  };
  const groups = { operational: group("operational"), simulation: group("simulation") };
  return { verdict: groups.operational.verdict, verdict_scope: "operational", groups, generated_at: at(100), entries };
}

function models() {
  return MODELS.map((m) => ({
    ...m,
    evaluations: Object.entries(EVALS[m.name] ?? {}).map(([task, [seq, status, score]]) => ({ task, status, seq, score, stale: null })),
  }));
}

const BY_DAY = [
  { day: "2026-12-11", requests: 41, routed: 38, refused: 3, owned: 30, usd: 0.0123 },
  { day: "2026-12-12", requests: 57, routed: 55, refused: 2, owned: 47, usd: 0.0101 },
  { day: "2026-12-13", requests: 64, routed: 60, refused: 4, owned: 56, usd: 0.0062 },
];
function usage() {
  const sum = (k) => BY_DAY.reduce((a, d) => a + d[k], 0);
  const routed = sum("routed");
  const owned = sum("owned");
  return {
    requests: sum("requests"),
    by_decision: { routed, refused: sum("refused") },
    by_location: { owned, external: routed - owned },
    by_class: { public: routed - 20, confidential: 20 },
    by_model: { "qwen-0.5b": owned, "gpt-4o-mini": routed - owned },
    owned_share: owned / routed,
    usd: Math.round(sum("usd") * 1e4) / 1e4,
    usd_unknown_requests: 0,
    by_day: BY_DAY,
  };
}

function route(q) {
  const dep = q.get("task") ? Object.values(state.current).find((d) => d.task === q.get("task")) ?? null : null;
  return {
    task: q.get("task"), data_class: q.get("class") ?? "public", allowed_locations: ["owned", "confidential", "external"], deployment: dep,
    selected: dep?.model ?? "qwen-0.5b", prefer: "cost",
    candidates: models().map((m) => ({ model: m.name, provider: m.provider, location: m.location, eligible: true, reasons: [], evaluation: null })),
    refusal: null,
  };
}

/* ───────── HTTP ───────── */

function send(res, status, body) {
  res.writeHead(status, { "content-type": "application/json" });
  res.end(JSON.stringify(body));
}
const err = (res, status, type, message) => send(res, status, { error: { type, message } });

async function readBody(req) {
  let s = "";
  for await (const c of req) s += c;
  return s ? JSON.parse(s) : {};
}

function deploy(res, body) {
  const { alias, model, task } = body ?? {};
  if (typeof alias !== "string" || typeof model !== "string") return err(res, 400, "bad_request", "alias and model are required");
  if (!MODELS.some((m) => m.name === model)) return err(res, 409, "refused", `not deploying ${model}: no model named ${model} in intelos.toml`);
  if (!task) return err(res, 409, "refused", `not deploying ${model} to ${alias}: the policy requires an evaluation, so a task is required`);
  const ev = EVALS[model]?.[task];
  if (!ev) return err(res, 409, "refused", `not deploying ${model} for ${task}: no evaluation of ${model} on ${task} in the ledger`);
  const [seq, status, score] = ev;
  if (status !== "pass") return err(res, 409, "refused", `not deploying ${model} for ${task}: evaluation #${seq} is ${status} (score ${score} below the task's minimum 0.85)`);
  if (state.current[alias]?.model === model && state.current[alias]?.task === task) return send(res, 200, { outcome: "unchanged", message: `${alias} already serves ${model}` });
  const r = deployRecord(alias, model, task, seq, "api");
  send(res, 201, { outcome: "recorded", seq: r.seq, title: r.title, evaluation_seq: seq });
}

function rollback(res, alias) {
  const stack = state.stacks[alias];
  if (!stack) return err(res, 404, "not_found", `no deployment named ${alias}`);
  if (stack.length < 2) return err(res, 409, "refused", `not rolling back ${alias}: no earlier model to roll back to`);
  const from = stack.pop();
  const to = stack.pop();
  const r = deployRecord(alias, to.model, to.task, EVALS[to.model]?.[to.task]?.[0] ?? null, "api", `rollback ${alias}: ${from.model} → ${to.model}`);
  send(res, 201, { outcome: "recorded", seq: r.seq, title: r.title, evaluation_seq: r.detail.evaluation_seq });
}

reset();

createServer(async (req, res) => {
  const url = new URL(req.url, "http://stub");
  const p = url.pathname;
  try {
    if (p === "/__reset" && req.method === "POST") return reset(), send(res, 200, { ok: true });
    if (p === "/__config" && req.method === "POST") {
      const b = await readBody(req);
      if (typeof b.writes_enabled === "boolean") state.writesEnabled = b.writes_enabled;
      return send(res, 200, { ok: true });
    }
    if (p === "/__requests") return send(res, 200, state.requests);
    if (p === "/__legacy_posture" && req.method === "POST") {
      state.legacyPosture = true;
      return send(res, 200, { ok: true });
    }
    if (p === "/__malformed_simulation" && req.method === "POST") {
      const r = append({
        source: "chronos", subject: "simulation:raft/prevote-lossy", kind: "simulation_run", status: "pass",
        title: "Chronos PASS · simulation of raft · prevote-lossy · seed 7 · 13 invariants held, 6 not exercised · simulated, not observed",
        detail: { spec: "chronos.simulation-evidence/1", evidence_class: "simulated result", malformed: "detail.replay is missing" },
      });
      return send(res, 200, { seq: r.seq });
    }
    if (p === "/__simulation" && req.method === "POST") {
      const r = append({
        source: "chronos", subject: "simulation:raft/power-later-torn", kind: "simulation_run", status: "fail",
        title: "Chronos FAIL · simulation of raft · power-later-torn · seed 188 · 1 invariant failed · simulated, not observed",
        detail: { spec: "chronos.simulation-evidence/1", evidence_class: "simulated result" },
      });
      return send(res, 200, { seq: r.seq });
    }

    const authorized = req.headers.authorization === `Bearer ${TOKEN}`;
    state.lastActor = req.headers["x-intelos-actor"] ?? null;
    state.requests.push({ method: req.method, path: p, actor: state.lastActor, authorized });
    if (!authorized) return err(res, 401, "unauthorized", "missing or wrong bearer token");

    if (req.method === "GET") {
      if (p === "/api/v1/health") return send(res, 200, { ok: true, version: "0.1.0-stub", workspace: "/srv/e2e-workspace", writes_enabled: state.writesEnabled, records: state.records.length });
      if (p === "/api/v1/status") return send(res, 200, posture());
      if (p === "/api/v1/records") {
        const limit = Math.min(Number(url.searchParams.get("limit")) || 50, 1000);
        let rows = [...state.records].reverse();
        for (const f of ["source", "subject", "kind", "status"]) {
          const v = url.searchParams.get(f);
          if (v) rows = rows.filter((r) => r[f] === v);
        }
        return send(res, 200, rows.slice(0, limit));
      }
      const m = p.match(/^\/api\/v1\/records\/(\d+)$/);
      if (m) {
        const r = state.records.find((x) => x.seq === Number(m[1]));
        return r ? send(res, 200, r) : err(res, 404, "not_found", `no record #${m[1]}`);
      }
      if (p === "/api/v1/verify") return send(res, 200, { ok: true, records: state.records.length, head: state.records.at(-1)?.hash ?? null, error: null });
      if (p === "/api/v1/models") return send(res, 200, models());
      if (p === "/api/v1/deployments") return send(res, 200, { current: state.current, history: state.records.filter((r) => r.kind === "deployment").reverse() });
      if (p === "/api/v1/usage") return send(res, 200, usage());
      if (p === "/api/v1/policy") return send(res, 200, { policy_sha256: sha("policy"), approved: true, approval_seq: null, signed_by: null, reason: null, changes: [] });
      if (p === "/api/v1/route") return send(res, 200, route(url.searchParams));
    }
    if (req.method === "POST") {
      if (!state.writesEnabled) return err(res, 403, "writes_disabled", "writes are disabled: intelos api was started without INTELOS_API_TOKEN");
      const body = await readBody(req).catch(() => null);
      if (body === null) return err(res, 400, "bad_request", "body is not JSON");
      if (p === "/api/v1/deployments") return deploy(res, body);
      const m = p.match(/^\/api\/v1\/deployments\/([^/]+)\/rollback$/);
      if (m) return rollback(res, decodeURIComponent(m[1]));
    }
    err(res, 404, "not_found", `no route for ${req.method} ${p}`);
  } catch (e) {
    err(res, 500, "internal", String(e));
  }
}).listen(PORT, "127.0.0.1", () => console.log(`control-api stub on http://127.0.0.1:${PORT}`));
