/**
 * The live bridge endpoint. GET for reads, POST only for the gateway (which
 * itself enforces policy and records evidence). Never writes the ledger.
 */
import { NextResponse, type NextRequest } from "next/server";
import { DEMO_ONLY } from "@/lib/demo-only";
import { Unavailable, gateway, intelos, neuralsurgeon, policyFile, reportFile } from "@/lib/server/bridge";

export const dynamic = "force-dynamic";

type Ctx = { params: Promise<{ path: string[] }> };

function fail(e: unknown) {
  if (e instanceof Unavailable) return NextResponse.json({ ok: false, unavailable: true, error: e.message });
  return NextResponse.json({ ok: false, unavailable: false, error: e instanceof Error ? e.message : String(e) }, { status: 502 });
}

export async function GET(req: NextRequest, { params }: Ctx) {
  if (DEMO_ONLY) return NextResponse.json({ ok: false, unavailable: false, error: "not available in the public demo" }, { status: 404 });
  const [area, ...rest] = (await params).path;
  const q = req.nextUrl.searchParams;
  try {
    let data: unknown;
    if (area === "intelos") data = await intelos(rest[0] ?? "", q);
    else if (area === "ns" && rest[0] === "runs") data = await neuralsurgeon("/api/runs");
    else if (area === "ns" && rest[0] === "run") data = await neuralsurgeon(`/api/run?id=${encodeURIComponent(q.get("id") ?? "")}`);
    else if (area === "policy-file") data = await policyFile();
    else if (area === "report" && rest[0] === "codeproof") data = await reportFile("CODEPROOF_REPORT");
    else if (area === "report" && rest[0] === "aegisq") data = await reportFile("AEGISQ_REPORT");
    else return NextResponse.json({ ok: false, unavailable: false, error: "unknown live endpoint" }, { status: 404 });
    return NextResponse.json({ ok: true, data });
  } catch (e) {
    return fail(e);
  }
}

export async function POST(req: NextRequest, { params }: Ctx) {
  if (DEMO_ONLY) return NextResponse.json({ ok: false, unavailable: false, error: "not available in the public demo" }, { status: 404 });
  const [area, sub] = (await params).path;
  if (area !== "gateway" || (sub !== "chat" && sub !== "route")) {
    return NextResponse.json({ ok: false, unavailable: false, error: "unknown live endpoint" }, { status: 404 });
  }
  try {
    const body = await req.json();
    const r = await gateway(sub === "chat" ? "chat/completions" : "route", body);
    return NextResponse.json({ ok: true, data: r });
  } catch (e) {
    return fail(e);
  }
}
