import "server-only";
/**
 * Server-side client for the IntelligenceOS control-plane API (`intelos api`,
 * docs/CONTROL_API.md). Runs only inside the Studio's Next.js server.
 *
 *  - INTELOS_API_URL   base URL of `intelos api`, e.g. http://127.0.0.1:8788
 *  - INTELOS_API_TOKEN the operator bearer token. Read here and sent only to
 *                      INTELOS_API_URL; it never reaches the browser and is
 *                      never echoed in a response or an error message.
 *
 * Every response is parsed strictly as JSON. The server's error envelope
 * `{"error": {"type", "message"}}` becomes a typed failure; anything else that
 * is not a 2xx with a JSON body is reported as a protocol error, never as data.
 */

export const API_ACTOR = "studio";
const READ_TIMEOUT_MS = 15_000;
const WRITE_TIMEOUT_MS = 30_000;

export type ApiErrorType = "unauthorized" | "writes_disabled" | "bad_request" | "not_found" | "refused" | "internal";
/** Failures that did not come from the server's error envelope. */
export type ClientErrorType = "unreachable" | "timeout" | "protocol";

export type ApiResult<T = unknown> =
  | { ok: true; status: number; data: T }
  | { ok: false; status: number | null; type: ApiErrorType | ClientErrorType; message: string };

const API_ERROR_TYPES = new Set<string>(["unauthorized", "writes_disabled", "bad_request", "not_found", "refused", "internal"]);

function baseUrl(): URL | null {
  const raw = process.env.INTELOS_API_URL?.trim();
  if (!raw) return null;
  try {
    const u = new URL(raw);
    if (u.protocol !== "http:" && u.protocol !== "https:") return null;
    return u;
  } catch {
    return null;
  }
}

/** True when live reads and writes should go to `intelos api` instead of the CLI bridge. */
export function controlApiConfigured(): boolean {
  return baseUrl() != null;
}

/** What the Studio may tell the browser about its configuration: the host, never the token. */
export function controlApiPublicInfo() {
  const u = baseUrl();
  return {
    configured: u != null,
    invalidUrl: Boolean(process.env.INTELOS_API_URL?.trim()) && u == null,
    host: u?.host ?? null,
    tokenConfigured: Boolean(process.env.INTELOS_API_TOKEN),
  };
}

function headers(json: boolean): Record<string, string> {
  const h: Record<string, string> = { accept: "application/json", "x-intelos-actor": API_ACTOR };
  if (json) h["content-type"] = "application/json";
  const token = process.env.INTELOS_API_TOKEN;
  if (token) h.authorization = `Bearer ${token}`;
  return h;
}

function scrub(text: string): string {
  const token = process.env.INTELOS_API_TOKEN;
  return token ? text.split(token).join("[token]") : text;
}

async function request<T>(method: "GET" | "POST", path: string, params?: URLSearchParams, body?: unknown): Promise<ApiResult<T>> {
  const base = baseUrl();
  if (!base) return { ok: false, status: null, type: "unreachable", message: "INTELOS_API_URL is not set to an http(s) URL." };
  const url = new URL(`${base.pathname.replace(/\/$/, "")}${path}`, base);
  if (params) for (const [k, v] of params) url.searchParams.append(k, v);

  let res: Response;
  try {
    res = await fetch(url, {
      method,
      headers: headers(body !== undefined),
      body: body === undefined ? undefined : JSON.stringify(body),
      cache: "no-store",
      redirect: "error",
      signal: AbortSignal.timeout(method === "GET" ? READ_TIMEOUT_MS : WRITE_TIMEOUT_MS),
    });
  } catch (e) {
    const err = e as Error & { cause?: { code?: string } };
    if (err.name === "TimeoutError" || err.name === "AbortError") {
      return { ok: false, status: null, type: "timeout", message: `The control API at ${base.host} did not answer within ${(method === "GET" ? READ_TIMEOUT_MS : WRITE_TIMEOUT_MS) / 1000}s.` };
    }
    const code = err.cause?.code ? ` (${err.cause.code})` : "";
    return { ok: false, status: null, type: "unreachable", message: scrub(`Could not reach the control API at ${base.host}${code}. Start \`intelos api\` or correct INTELOS_API_URL.`) };
  }

  const text = await res.text();
  let json: unknown;
  try {
    json = JSON.parse(text);
  } catch {
    return { ok: false, status: res.status, type: "protocol", message: `The control API answered ${res.status} with a body that is not JSON.` };
  }

  if (res.ok) return { ok: true, status: res.status, data: json as T };

  const env = (json as { error?: { type?: unknown; message?: unknown } } | null)?.error;
  if (env && typeof env.type === "string" && typeof env.message === "string") {
    const type = API_ERROR_TYPES.has(env.type) ? (env.type as ApiErrorType) : "internal";
    return { ok: false, status: res.status, type, message: scrub(env.message) };
  }
  return { ok: false, status: res.status, type: "protocol", message: `The control API answered ${res.status} without an error envelope.` };
}

/* ───────── reads ───────── */

export interface ApiHealth {
  ok: boolean;
  version: string | null;
  workspace: string | null;
  writes_enabled: boolean;
  records: number | null;
}

export async function health(): Promise<ApiResult<ApiHealth>> {
  const r = await request<Record<string, unknown>>("GET", "/api/v1/health");
  if (!r.ok) return r;
  const d = r.data;
  if (typeof d !== "object" || d == null || typeof d.writes_enabled !== "boolean") {
    return { ok: false, status: r.status, type: "protocol", message: "The control API's /api/v1/health response has no boolean writes_enabled." };
  }
  return {
    ok: true,
    status: r.status,
    data: {
      ok: d.ok === true,
      version: typeof d.version === "string" ? d.version : null,
      workspace: typeof d.workspace === "string" ? d.workspace : null,
      writes_enabled: d.writes_enabled,
      records: typeof d.records === "number" ? d.records : null,
    },
  };
}

const FILTER = /^\w[\w.\/-]{0,127}$/;

/**
 * Maps the bridge's read commands (the names the browser already uses) onto
 * the control API. Same allow-list and the same input validation as the CLI
 * bridge, so switching backends never widens what the browser can ask for.
 */
const READ_PATHS: Record<string, (p: URLSearchParams) => { path: string; params?: URLSearchParams } | null> = {
  status: (p) => {
    const q = new URLSearchParams();
    const maxAge = p.get("max_age");
    if (maxAge && /^\d{1,6}[smhdw]$/.test(maxAge)) q.set("max_age", maxAge);
    // Display filter only; the API's verdicts still cover the whole ledger.
    const source = p.get("source");
    if (source && /^[a-z0-9_.-]{1,64}$/.test(source)) q.set("source", source);
    return { path: "/api/v1/status", params: q };
  },
  log: (p) => {
    const q = new URLSearchParams({ limit: String(Math.min(Math.max(Number(p.get("limit")) || 500, 1), 1000) | 0) });
    for (const f of ["source", "subject", "kind", "status"]) {
      const v = p.get(f);
      if (v && FILTER.test(v)) q.set(f, v);
    }
    return { path: "/api/v1/records", params: q };
  },
  show: (p) => {
    const seq = Number(p.get("seq"));
    if (!Number.isInteger(seq) || seq < 0) return null;
    return { path: `/api/v1/records/${seq}` };
  },
  verify: () => ({ path: "/api/v1/verify" }),
  models: () => ({ path: "/api/v1/models" }),
  deployments: () => ({ path: "/api/v1/deployments" }),
  usage: (p) => {
    const q = new URLSearchParams();
    const since = p.get("since");
    if (since && /^\d{1,6}[smhdw]$/.test(since)) q.set("since", since);
    return { path: "/api/v1/usage", params: q };
  },
  "policy-status": () => ({ path: "/api/v1/policy" }),
  route: (p) => {
    const q = new URLSearchParams();
    const task = p.get("task");
    const dc = p.get("data_class");
    const model = p.get("model");
    if (task && /^\w[\w.-]{0,63}$/.test(task)) q.set("task", task);
    if (dc && /^\w[\w.-]{0,31}$/.test(dc)) q.set("class", dc);
    if (model && /^\w[\w.:/-]{0,127}$/.test(model)) q.set("model", model);
    return { path: "/api/v1/route", params: q };
  },
};

export function readCommandKnown(cmd: string) {
  return cmd in READ_PATHS;
}

export async function read(cmd: string, params: URLSearchParams): Promise<ApiResult> {
  const build = READ_PATHS[cmd];
  if (!build) return { ok: false, status: null, type: "bad_request", message: `"${cmd}" is not on the Studio's read allow-list.` };
  const target = build(params);
  if (!target) return { ok: false, status: null, type: "bad_request", message: `Invalid parameters for ${cmd}.` };
  return request("GET", target.path, target.params);
}

/** The API path a read command maps to, for provenance notes ("GET /api/v1/status"). */
export function readPathFor(cmd: string): string | null {
  const build = READ_PATHS[cmd];
  return build ? (build(new URLSearchParams({ seq: "0" }))?.path.replace(/\/0$/, "/{seq}") ?? null) : null;
}

/* ───────── writes ───────── */

export interface DeployBody {
  alias: string;
  model: string;
  task?: string;
}

export function deploy(body: DeployBody): Promise<ApiResult> {
  const payload: DeployBody = { alias: body.alias, model: body.model };
  if (body.task) payload.task = body.task;
  return request("POST", "/api/v1/deployments", undefined, payload);
}

export function rollback(alias: string): Promise<ApiResult> {
  return request("POST", `/api/v1/deployments/${encodeURIComponent(alias)}/rollback`, undefined, {});
}
