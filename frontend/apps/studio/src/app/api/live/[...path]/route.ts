/**
 * The live bridge endpoint.
 *
 * Reads (GET): intelos reads go to the control API (`intelos api`) when
 * INTELOS_API_URL is set, otherwise to the read-only CLI bridge, unchanged.
 * The browser asks for the same command names either way.
 *
 * Writes (POST): only the gateway (which enforces policy itself) and the two
 * evidence-gated deployment writes, which go to the control API and nowhere
 * else. The CLI bridge never writes. Deployment writes must come from a
 * same-origin page of this Studio (see checkWriteOrigin).
 */
import { NextResponse, type NextRequest } from "next/server";
import { z } from "zod";
import { DEMO_ONLY } from "@/lib/demo-only";
import { Unavailable, gateway, intelos, intelosConfigured, neuralsurgeon, policyFile, reportFile } from "@/lib/server/bridge";
import * as control from "@/lib/server/control-api";
import { STUDIO_WRITE_HEADER, type BackendInfo, type WriteResult } from "@/lib/services/contract";
import { WriteOutcome } from "@/lib/services/schemas";

export const dynamic = "force-dynamic";

type Ctx = { params: Promise<{ path: string[] }> };

/** A cross-site form cannot set this header, and a cross-site fetch that sets it needs a CORS preflight this route never grants. */
const WRITE_HEADER = STUDIO_WRITE_HEADER;

function fail(e: unknown) {
  if (e instanceof Unavailable) return NextResponse.json({ ok: false, unavailable: true, error: e.message });
  return NextResponse.json({ ok: false, unavailable: false, error: e instanceof Error ? e.message : String(e) }, { status: 502 });
}

const notFound = () => NextResponse.json({ ok: false, unavailable: false, error: "unknown live endpoint" }, { status: 404 });

/* ───────── reads through the control API ───────── */

async function readViaApi(cmd: string, q: URLSearchParams) {
  const host = control.controlApiPublicInfo().host;
  const r = await control.read(cmd, q);
  if (r.ok) return NextResponse.json({ ok: true, data: r.data, via: "api", path: control.readPathFor(cmd) });
  if (r.type === "unauthorized") {
    return NextResponse.json({
      ok: false,
      unavailable: true,
      error: `The control API at ${host} refused the Studio's credentials (${r.message}). Set INTELOS_API_TOKEN on the Studio server to the token \`intelos api\` was started with.`,
    });
  }
  if (r.type === "unreachable" || r.type === "timeout") return NextResponse.json({ ok: false, unavailable: true, error: r.message });
  return NextResponse.json({ ok: false, unavailable: false, error: `${r.type}: ${r.message}` }, { status: r.type === "not_found" ? 404 : 502 });
}

/* ───────── which backend, and can it write ───────── */

async function backendInfo(): Promise<BackendInfo> {
  const info = control.controlApiPublicInfo();
  const base: BackendInfo = {
    kind: info.configured ? "api" : "cli",
    apiHost: info.host,
    tokenConfigured: info.tokenConfigured,
    cliConfigured: intelosConfigured(),
    writesEnabled: false,
    writesReason: "",
    version: null,
    workspace: null,
    records: null,
    healthError: null,
  };
  if (!info.configured) {
    base.writesReason = info.invalidUrl
      ? "INTELOS_API_URL is set but is not an http(s) URL, so live mode uses the read-only CLI bridge. Deploy and roll back from the command line."
      : "Live mode reads through the CLI bridge, which is read-only by construction. Set INTELOS_API_URL (and INTELOS_API_TOKEN) on the Studio server to a running `intelos api` to deploy and roll back from here.";
    return base;
  }
  const h = await control.health();
  if (!h.ok) {
    base.healthError = h.message;
    base.writesReason =
      h.type === "unauthorized"
        ? `The control API at ${info.host} refused the Studio's token. Set INTELOS_API_TOKEN to the token \`intelos api\` was started with.`
        : `The control API at ${info.host} did not answer its health check, so writes are off: ${h.message}`;
    return base;
  }
  base.version = h.data.version;
  base.workspace = h.data.workspace;
  base.records = h.data.records;
  base.writesEnabled = h.data.writes_enabled;
  base.writesReason = h.data.writes_enabled
    ? `The control API at ${info.host} accepts deployments and rollbacks. It applies the same evidence and policy checks as the CLI and records each write in the ledger.`
    : `The control API at ${info.host} reports writes disabled: \`intelos api\` was started without INTELOS_API_TOKEN. Start it with a token and set the same INTELOS_API_TOKEN on the Studio server.`;
  if (h.data.writes_enabled && !info.tokenConfigured) {
    base.writesEnabled = false;
    base.writesReason = `The control API at ${info.host} accepts writes, but the Studio server has no INTELOS_API_TOKEN to send. Set it to the token \`intelos api\` was started with.`;
  }
  return base;
}

/* ───────── deployment writes ───────── */

/**
 * CSRF protection for the deployment writes. All of these must hold:
 *  1. the request carries the custom `x-studio-write: 1` header (simple
 *     cross-site requests cannot; preflighted ones are never allowed here);
 *  2. it carries an Origin header whose host equals the host this Studio is
 *     served on (x-forwarded-host, else host);
 *  3. when the browser sends Sec-Fetch-Site, it says same-origin;
 *  4. the body is application/json.
 */
function checkWriteOrigin(req: NextRequest): string | null {
  if (req.headers.get(WRITE_HEADER) !== "1") return `missing ${WRITE_HEADER} header`;
  const origin = req.headers.get("origin");
  if (!origin) return "missing Origin header";
  let originHost: string;
  try {
    originHost = new URL(origin).host;
  } catch {
    return "malformed Origin header";
  }
  const host = req.headers.get("x-forwarded-host")?.split(",")[0]?.trim() || req.headers.get("host");
  if (!host || originHost !== host) return "cross-origin request";
  const site = req.headers.get("sec-fetch-site");
  if (site && site !== "same-origin") return "cross-site request";
  if (!(req.headers.get("content-type") ?? "").toLowerCase().startsWith("application/json")) return "body must be application/json";
  return null;
}

const NAME = /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/;
const DeployBody = z.object({
  alias: z.string().regex(NAME, "alias: letters, digits, dot, dash or underscore"),
  model: z.string().regex(/^[A-Za-z0-9][\w.:/-]{0,127}$/, "model: not a valid model name"),
  task: z.string().regex(NAME, "task: letters, digits, dot, dash or underscore").optional(),
});

async function writeViaApi(kind: "deploy" | "rollback", payload: { alias: string; model?: string; task?: string }): Promise<NextResponse> {
  const info = control.controlApiPublicInfo();
  const disabled = (message: string) => NextResponse.json({ ok: true, data: { outcome: "disabled", message } satisfies WriteResult });
  if (!info.configured) {
    return disabled("Nothing was sent: live mode reads through the CLI bridge, which never writes. Set INTELOS_API_URL and INTELOS_API_TOKEN on the Studio server to a running `intelos api`, or run the command shown on the command line.");
  }
  const r = kind === "deploy" ? await control.deploy({ alias: payload.alias, model: payload.model!, task: payload.task }) : await control.rollback(payload.alias);

  if (r.ok) {
    const parsed = WriteOutcome.safeParse(r.data);
    if (!parsed.success) {
      return NextResponse.json(
        { ok: false, unavailable: false, error: `The control API answered ${r.status} with an unexpected body. Check the ledger to see whether the ${kind} was recorded before retrying.` },
        { status: 502 },
      );
    }
    const o = parsed.data;
    const data: WriteResult = o.outcome === "recorded" ? { outcome: "recorded", seq: o.seq, title: o.title, evaluation_seq: o.evaluation_seq ?? null } : o;
    return NextResponse.json({ ok: true, data });
  }
  switch (r.type) {
    case "refused":
      return NextResponse.json({ ok: true, data: { outcome: "refused", message: r.message } satisfies WriteResult });
    case "writes_disabled":
      return disabled(`${r.message} (\`intelos api\` accepts writes only when it is started with INTELOS_API_TOKEN.)`);
    case "unauthorized":
      return disabled(`The control API at ${info.host} refused the Studio's credentials (${r.message}). Set INTELOS_API_TOKEN on the Studio server to the token \`intelos api\` was started with.`);
    case "unreachable":
      return NextResponse.json({ ok: false, unavailable: false, error: `${r.message} Nothing was recorded.` }, { status: 502 });
    case "timeout":
      return NextResponse.json(
        { ok: false, unavailable: false, error: `${r.message} The ${kind} may or may not have been recorded: check the ledger before retrying.` },
        { status: 504 },
      );
    default:
      return NextResponse.json({ ok: false, unavailable: false, error: `${r.type}: ${r.message}` }, { status: r.status && r.status >= 400 && r.status < 500 ? r.status : 502 });
  }
}

/* ───────── handlers ───────── */

export async function GET(req: NextRequest, { params }: Ctx) {
  if (DEMO_ONLY) return NextResponse.json({ ok: false, unavailable: false, error: "not available in the public demo" }, { status: 404 });
  const [area, ...rest] = (await params).path;
  const q = req.nextUrl.searchParams;
  try {
    if (area === "backend") return NextResponse.json({ ok: true, data: await backendInfo() });
    if (area === "intelos" && control.controlApiConfigured()) return await readViaApi(rest[0] ?? "", q);
    let data: unknown;
    if (area === "intelos") data = await intelos(rest[0] ?? "", q);
    else if (area === "ns" && rest[0] === "runs") data = await neuralsurgeon("/api/runs");
    else if (area === "ns" && rest[0] === "run") data = await neuralsurgeon(`/api/run?id=${encodeURIComponent(q.get("id") ?? "")}`);
    else if (area === "policy-file") data = await policyFile();
    else if (area === "report" && rest[0] === "codeproof") data = await reportFile("CODEPROOF_REPORT");
    else if (area === "report" && rest[0] === "aegisq") data = await reportFile("AEGISQ_REPORT");
    else return notFound();
    return NextResponse.json({ ok: true, data, via: area === "intelos" ? "cli" : undefined });
  } catch (e) {
    return fail(e);
  }
}

export async function POST(req: NextRequest, { params }: Ctx) {
  if (DEMO_ONLY) return NextResponse.json({ ok: false, unavailable: false, error: "not available in the public demo" }, { status: 404 });
  const path = (await params).path;

  // /api/live/control/deployments and /api/live/control/deployments/{alias}/rollback
  if (path[0] === "control" && path[1] === "deployments") {
    const isDeploy = path.length === 2;
    const isRollback = path.length === 4 && path[3] === "rollback";
    if (!isDeploy && !isRollback) return notFound();
    const why = checkWriteOrigin(req);
    if (why) return NextResponse.json({ ok: false, unavailable: false, error: `Write rejected by the Studio: ${why}.` }, { status: 403 });
    try {
      if (isDeploy) {
        const body = DeployBody.safeParse(await req.json().catch(() => null));
        if (!body.success) return NextResponse.json({ ok: false, unavailable: false, error: body.error.issues.map((i) => i.message).join("; ") }, { status: 400 });
        return await writeViaApi("deploy", body.data);
      }
      const alias = path[2];
      if (!NAME.test(alias)) return NextResponse.json({ ok: false, unavailable: false, error: "alias: letters, digits, dot, dash or underscore" }, { status: 400 });
      return await writeViaApi("rollback", { alias });
    } catch (e) {
      return fail(e);
    }
  }

  const [area, sub] = path;
  if (area !== "gateway" || (sub !== "chat" && sub !== "route")) return notFound();
  try {
    const body = await req.json();
    const r = await gateway(sub === "chat" ? "chat/completions" : "route", body);
    return NextResponse.json({ ok: true, data: r });
  } catch (e) {
    return fail(e);
  }
}
