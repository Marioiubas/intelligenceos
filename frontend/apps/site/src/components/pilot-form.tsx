"use client";
import { useState, type FormEvent, type ReactNode } from "react";
import { VOLUMES } from "@/lib/pilot";

type State = { kind: "idle" } | { kind: "sending" } | { kind: "sent" } | { kind: "closed" } | { kind: "error"; message: string; fields?: Record<string, string> };

const input = "mt-1.5 block w-full rounded-control border border-line-strong bg-paper px-3 py-2.5 text-[15px] text-ink placeholder:text-faint hover:border-muted focus:border-ink focus:outline-none aria-[invalid=true]:border-fail";

function Field({ id, label, hint, error, children }: { id: string; label: string; hint?: string; error?: string; children: ReactNode }) {
  return (
    <div>
      <label htmlFor={id} className="text-sm font-medium text-ink">
        {label}
        {hint && <span className="font-normal text-muted"> {hint}</span>}
      </label>
      {children}
      {error && (
        <p id={`${id}-error`} className="mt-1.5 text-sm text-fail">
          {error}
        </p>
      )}
    </div>
  );
}

export function PilotForm() {
  const [state, setState] = useState<State>({ kind: "idle" });
  const fields = state.kind === "error" ? (state.fields ?? {}) : {};

  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    setState({ kind: "sending" });
    const data = Object.fromEntries(new FormData(e.currentTarget));
    try {
      const res = await fetch("/api/pilot", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(data) });
      if (res.ok) return setState({ kind: "sent" });
      if (res.status === 503) return setState({ kind: "closed" });
      const body = await res.json().catch(() => ({}));
      if (res.status === 422) return setState({ kind: "error", message: "Check the highlighted fields.", fields: body.fields });
      setState({ kind: "error", message: "The application didn't send. Try again in a minute." });
    } catch {
      setState({ kind: "error", message: "The application didn't send. Check your connection and try again." });
    }
  }

  if (state.kind === "sent") {
    return (
      <div role="status">
        <h3 className="text-lg font-semibold text-ink">Application sent.</h3>
        <p className="mt-2 text-[15px] text-muted">We read every one and reply by email to the address you gave.</p>
      </div>
    );
  }
  if (state.kind === "closed") {
    return (
      <div role="status">
        <h3 className="text-lg font-semibold text-ink">Online applications aren&apos;t open yet.</h3>
        <p className="mt-2 text-[15px] text-muted">Your details were not sent. Online applications open once the pilot inbox is connected.</p>
      </div>
    );
  }

  const err = (k: string) => (fields[k] ? { "aria-invalid": true, "aria-describedby": `${k}-error` } : {});
  return (
    <form onSubmit={submit} noValidate className="space-y-5">
      <h3 className="text-lg font-semibold text-ink">Apply for a pilot</h3>
      <div className="grid gap-5 sm:grid-cols-2">
        <Field id="name" label="Name" error={fields.name}>
          <input id="name" name="name" autoComplete="name" required className={input} {...err("name")} />
        </Field>
        <Field id="email" label="Work email" error={fields.email}>
          <input id="email" name="email" type="email" autoComplete="email" required className={input} {...err("email")} />
        </Field>
      </div>
      <Field id="company" label="Company" error={fields.company}>
        <input id="company" name="company" autoComplete="organization" required className={input} {...err("company")} />
      </Field>
      <Field id="workflow" label="The workflow" hint="what goes in, what should come out" error={fields.workflow}>
        <textarea id="workflow" name="workflow" rows={4} required placeholder="For example: route incoming support tickets to one of 12 queues." className={input} {...err("workflow")} />
      </Field>
      <Field id="volume" label="Requests a month" error={fields.volume}>
        <select id="volume" name="volume" required defaultValue="" className={input} {...err("volume")}>
          <option value="" disabled>
            Choose one
          </option>
          {VOLUMES.map((v) => (
            <option key={v}>{v}</option>
          ))}
        </select>
      </Field>
      <Field id="hardware" label="Hardware you have" hint="optional" error={fields.hardware}>
        <input id="hardware" name="hardware" placeholder="For example: two workstations with 24 GB GPUs" className={input} {...err("hardware")} />
      </Field>
      <div aria-hidden="true" className="absolute -left-[9999px]">
        <label>
          Website <input name="website" tabIndex={-1} autoComplete="off" />
        </label>
      </div>
      <div className="flex flex-wrap items-center gap-4 pt-1">
        <button type="submit" disabled={state.kind === "sending"} className="rounded-control bg-ink px-5 py-3 font-medium text-paper hover:bg-ink-2 disabled:opacity-60">
          {state.kind === "sending" ? "Sending…" : "Send application"}
        </button>
        <p className="text-sm text-muted">Sent to the team by email. Nothing is stored on this site.</p>
      </div>
      {state.kind === "error" && (
        <p role="alert" className="text-sm text-fail">
          {state.message}
        </p>
      )}
    </form>
  );
}
