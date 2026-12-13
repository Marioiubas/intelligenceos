import { validatePilot } from "@/lib/pilot";

/**
 * Receives a pilot application and emails it to the team through Resend.
 * Nothing is stored. Configuration lives in the deployment's environment:
 *   RESEND_API_KEY  Resend API key with sending access
 *   PILOT_INBOX     address that receives applications
 *   PILOT_FROM      verified sender, e.g. "Intelligence OS <pilots@yourdomain>"
 * Without them the route answers 503 and the form says applications are closed,
 * so a missing setup never looks like a sent application.
 */
export async function POST(req: Request) {
  const key = process.env.RESEND_API_KEY;
  const to = process.env.PILOT_INBOX;
  const from = process.env.PILOT_FROM;
  if (!key || !to || !from) {
    return Response.json({ error: "not_configured" }, { status: 503 });
  }

  let body: Record<string, unknown>;
  try {
    const text = await req.text();
    if (text.length > 10_000) return Response.json({ error: "too_large" }, { status: 413 });
    body = JSON.parse(text);
  } catch {
    return Response.json({ error: "bad_request" }, { status: 400 });
  }

  // Honeypot: people never see this field; form-filling bots do.
  if (typeof body.website === "string" && body.website !== "") {
    return Response.json({ ok: true });
  }

  const result = validatePilot(body);
  if (!result.ok) return Response.json({ error: "invalid", fields: result.errors }, { status: 422 });
  const a = result.value;

  const text = [
    `Name: ${a.name}`,
    `Email: ${a.email}`,
    `Company: ${a.company}`,
    `Monthly requests: ${a.volume}`,
    `Hardware: ${a.hardware || "(not given)"}`,
    "",
    "Workflow:",
    a.workflow,
  ].join("\n");

  const res = await fetch("https://api.resend.com/emails", {
    method: "POST",
    headers: { Authorization: `Bearer ${key}`, "Content-Type": "application/json" },
    body: JSON.stringify({ from, to: [to], reply_to: a.email, subject: `Pilot application: ${a.company}`, text }),
  });
  if (!res.ok) {
    console.error("pilot: resend returned", res.status);
    return Response.json({ error: "send_failed" }, { status: 502 });
  }
  return Response.json({ ok: true });
}
