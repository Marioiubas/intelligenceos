/**
 * A demo re-implementation of intelos's routing rules (src/router.rs) so the
 * playground behaves faithfully without a gateway: data class decides the
 * allowed locations; a task requires a passing, fresh evaluation; a
 * deployment alias pins the model; `prefer = cost` picks the cheapest
 * eligible model; nothing eligible means a refusal, never a fallback.
 */
import type { RouteDecision } from "../schemas";
import type { ChatRequest, ChatResult, RouteRequest } from "../contract";
import { DEPLOYMENTS, LEDGER, MODELS, POLICY_CLASSES, PROVIDERS } from "./data";

const COST_RANK = { owned: 0, confidential: 1, external: 2 } as const;

export function demoRoute(req: RouteRequest): RouteDecision {
  const data_class = req.data_class || "confidential";
  const allowed = POLICY_CLASSES[data_class];
  if (!allowed) throw new Error(`unknown data class "${data_class}" (known: ${Object.keys(POLICY_CLASSES).join(", ")})`);

  const deployment = req.model && DEPLOYMENTS.current[req.model] ? DEPLOYMENTS.current[req.model] : null;
  const task = req.task || deployment?.task || null;
  const pool = deployment
    ? MODELS.filter((m) => m.name === deployment.model)
    : req.model && req.model !== "auto"
      ? MODELS.filter((m) => m.name === req.model)
      : MODELS;

  const candidates = pool.map((m) => {
    const reasons: string[] = [];
    if (!allowed.includes(m.location)) reasons.push(`data class ${data_class} is not allowed at ${m.location} locations`);
    const e = task ? m.evaluations.find((x) => x.task === task) : undefined;
    let evaluation: RouteDecision["candidates"][number]["evaluation"] = null;
    if (task) {
      if (!e || e.seq == null) reasons.push(`no evaluation of ${m.name} on task ${task}`);
      else {
        const rec = LEDGER.find((r) => r.seq === e.seq)!;
        const d = rec.detail as Record<string, number>;
        evaluation = { seq: e.seq, source: "intelos", status: e.status!, stale: e.stale, score: e.score, ci_low: d.ci_low ?? null, usd_per_request: d.usd_per_request ?? null, p50_latency_ms: d.p50_latency_ms ?? null, model_sha256: m.sha256 };
        if (e.status !== "pass") reasons.push(`evaluation #${e.seq} is ${e.status}`);
      }
    }
    return { model: m.name, provider: m.provider, location: m.location, eligible: reasons.length === 0, reasons, evaluation };
  });

  const eligible = candidates
    .filter((c) => c.eligible)
    .sort((a, b) => COST_RANK[a.location] - COST_RANK[b.location] || (a.evaluation?.usd_per_request ?? 0) - (b.evaluation?.usd_per_request ?? 0));
  const selected = eligible[0]?.model ?? null;

  return {
    task,
    data_class,
    allowed_locations: allowed,
    deployment,
    selected,
    prefer: "cost",
    candidates,
    refusal: selected
      ? null
      : `no eligible model for data class ${data_class}${task ? ` and task ${task}` : ""}: ` +
        candidates.map((c) => `${c.model} (${c.reasons.join("; ")})`).join(" · "),
  };
}

/** Plausible, deterministic demo completions per task. */
function demoComplete(task: string | null, input: string): string {
  if (task === "order-extraction") {
    const sku = input.match(/\b([A-Z]{2}-\d{3,5})\b/)?.[1] ?? null;
    const qty = input.match(/(?:x\s?|qty\s?|quantity\s?|\b)(\d{1,5})\s?(?:units|pcs|pieces|boxes|x\b)?/i)?.[1];
    return JSON.stringify({ sku, quantity: qty ? Number(qty) : null });
  }
  if (task === "ticket-routing") {
    const t = input.toLowerCase();
    const amount = Number(t.match(/€\s?(\d+)/)?.[1] ?? t.match(/(\d+)\s?(?:eur|€)/)?.[1] ?? NaN);
    if (/refund|charged twice|money back/.test(t)) return amount >= 200 ? "FIN-ESC" : "BILLING-L1";
    if (/broken|damaged|arrived/.test(t)) return "LOGI-CLAIMS";
    if (/where is|tracking|delivery/.test(t)) return "LOGI-TRACK";
    if (/api|webhook|token|500/.test(t)) return "PLAT-API";
    if (/password|login|2fa|hacked/.test(t)) return "ACCT-SEC";
    if (/quote|pricing|demo/.test(t)) return "SALES-NEW";
    return "GEN-INFO";
  }
  return "This is a demonstration response. In live mode, the Studio sends this conversation to your Intelligence OS gateway, which forwards it only to a model that the policy allows for this data class.";
}

export function demoChat(req: ChatRequest): ChatResult {
  const decision = demoRoute(req);
  const t0 = 0;
  if (!decision.selected) {
    return { ok: false, content: null, model: null, location: null, data_class: decision.data_class, latency_ms: 4, refusal: { message: decision.refusal ?? "policy_denied", decision } };
  }
  const m = MODELS.find((x) => x.name === decision.selected)!;
  const last = [...req.messages].reverse().find((x) => x.role === "user")?.content ?? "";
  const content = demoComplete(decision.task, last);
  const latency = decision.candidates.find((c) => c.model === m.name)?.evaluation?.p50_latency_ms ?? 900;
  return {
    ok: true,
    content,
    model: m.name,
    location: PROVIDERS.find((p) => p.name === m.provider)?.location ?? m.location,
    data_class: decision.data_class,
    latency_ms: t0 + latency,
    usage: { prompt_tokens: Math.ceil(last.length / 3.6) + 60, completion_tokens: Math.ceil(content.length / 3.6) },
  };
}
