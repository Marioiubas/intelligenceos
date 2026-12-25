import "server-only";
/**
 * Server-side bridge to the real engines. Runs only inside the Studio's
 * Next.js server, never in the browser. Read-only by construction:
 *
 *  - intelos: an allow-list of read commands, each run as
 *    `$INTELOS_BIN <cmd> --format json -C $INTELOS_WORKSPACE` via execFile
 *    (no shell). Nothing that writes the ledger or the policy is reachable.
 *  - gateway: POST to $INTELOS_GATEWAY_URL/v1/{chat/completions,route}.
 *  - NeuralSurgeon: GET $NEURALSURGEON_URL/api/{runs,run} with its token.
 *  - CodeProof / AegisQ: JSON report files named by env vars.
 *
 * When an engine is not configured, callers get { source: "unavailable" }
 * with the variable to set. Nothing is ever simulated here.
 */
import { execFile } from "node:child_process";
import { readFile } from "node:fs/promises";
import { promisify } from "node:util";

const run = promisify(execFile);

export class Unavailable extends Error {}

const READ_COMMANDS: Record<string, (p: URLSearchParams) => string[]> = {
  status: (p) => {
    // Display filter only; `intelos status` still computes every verdict.
    const source = p.get("source");
    return source && /^[a-z0-9_.-]{1,64}$/.test(source) ? ["status", "--source", source] : ["status"];
  },
  log: (p) => {
    const args = ["log", "--limit", String(Math.min(Number(p.get("limit")) || 500, 5000) | 0)];
    for (const f of ["source", "subject", "kind", "status"]) {
      const v = p.get(f);
      if (v && /^\w[\w.\/-]{0,127}$/.test(v)) args.push(`--${f}`, v);
    }
    return args;
  },
  show: (p) => ["show", String(Number(p.get("seq")) | 0)],
  verify: () => ["verify"],
  models: () => ["models"],
  deployments: () => ["deployments"],
  usage: () => ["usage"],
  "policy-status": () => ["policy", "status"],
  route: (p) => {
    const args = ["route"];
    const task = p.get("task");
    const dc = p.get("data_class");
    const model = p.get("model");
    if (task && /^\w[\w.-]{0,63}$/.test(task)) args.push("--task", task);
    if (dc && /^\w[\w.-]{0,31}$/.test(dc)) args.push("--class", dc);
    if (model && /^\w[\w.:/-]{0,127}$/.test(model)) args.push("--model", model);
    return args;
  },
};

export function intelosConfigured() {
  return Boolean(process.env.INTELOS_BIN && process.env.INTELOS_WORKSPACE);
}

export async function intelos(cmd: string, params: URLSearchParams): Promise<unknown> {
  const build = READ_COMMANDS[cmd];
  if (!build) throw new Error(`command "${cmd}" is not on the Studio's read-only allow-list`);
  const bin = process.env.INTELOS_BIN;
  const ws = process.env.INTELOS_WORKSPACE;
  if (!bin || !ws) throw new Unavailable("Set INTELOS_BIN and INTELOS_WORKSPACE on the Studio server to read a real workspace.");
  const args = [...build(params), "--format", "json", "-C", ws];
  try {
    const { stdout } = await run(bin, args, { timeout: 15_000, maxBuffer: 32 * 1024 * 1024 });
    return JSON.parse(stdout);
  } catch (e) {
    // intelos exits 1 (fail) or 3 (inconclusive) on gate-like commands but
    // still prints JSON on stdout; keep that output.
    const err = e as { stdout?: string; stderr?: string; code?: number };
    if (err.stdout) {
      try {
        return JSON.parse(err.stdout);
      } catch {
        /* fall through */
      }
    }
    throw new Error((err.stderr || String(e)).trim().slice(0, 600));
  }
}

export async function gateway(path: "chat/completions" | "route", body: unknown): Promise<{ status: number; json: unknown; ms: number; model: string | null; location: string | null }> {
  const base = process.env.INTELOS_GATEWAY_URL;
  if (!base) throw new Unavailable("Set INTELOS_GATEWAY_URL to a running `intelos serve` to use the playground in live mode.");
  const headers: Record<string, string> = { "content-type": "application/json" };
  const b = body as { data_class?: string; task?: string };
  if (b.data_class) headers["x-intelos-data-class"] = b.data_class;
  if (b.task) headers["x-intelos-task"] = b.task;
  if (process.env.INTELOS_GATEWAY_TOKEN) headers.authorization = `Bearer ${process.env.INTELOS_GATEWAY_TOKEN}`;
  const t0 = Date.now();
  const res = await fetch(`${base.replace(/\/$/, "")}/v1/${path}`, { method: "POST", headers, body: JSON.stringify(body), cache: "no-store" });
  const json = await res.json().catch(() => ({ error: { message: `non-JSON response (${res.status})` } }));
  return { status: res.status, json, ms: Date.now() - t0, model: res.headers.get("x-intelos-model"), location: res.headers.get("x-intelos-location") };
}

export async function neuralsurgeon(path: string): Promise<unknown> {
  const base = process.env.NEURALSURGEON_URL;
  if (!base) throw new Unavailable("Set NEURALSURGEON_URL (and NEURALSURGEON_TOKEN) to the address `neuralsurgeon open` prints.");
  const headers: Record<string, string> = {};
  if (process.env.NEURALSURGEON_TOKEN) headers.authorization = `Token ${process.env.NEURALSURGEON_TOKEN}`;
  const res = await fetch(`${base.replace(/\/$/, "")}${path}`, { headers, cache: "no-store" });
  if (!res.ok) throw new Error(`NeuralSurgeon answered ${res.status} for ${path}`);
  return res.json();
}

export async function policyFile(): Promise<string> {
  const ws = process.env.INTELOS_WORKSPACE;
  if (!ws) throw new Unavailable("Set INTELOS_WORKSPACE to show the workspace's intelos.toml.");
  return readFile(`${ws.replace(/\/$/, "")}/intelos.toml`, "utf8");
}

export async function reportFile(envVar: "CODEPROOF_REPORT" | "AEGISQ_REPORT"): Promise<unknown> {
  const path = process.env[envVar];
  if (!path) throw new Unavailable(`Set ${envVar} to the path of a JSON report to show it in live mode.`);
  return JSON.parse(await readFile(path, "utf8"));
}
