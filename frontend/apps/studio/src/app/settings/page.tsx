"use client";
import { PageHeader } from "@/components/shell/page-header";
import { Field, Mono, Panel } from "@/components/ui/primitives";
import { Caveat, MaturityBadge } from "@/components/ui/status";
import { useDataSource } from "@/lib/data-source";
import { useStudio } from "@/lib/hooks/use-studio";

const PLANNED = [
  { title: "Members and roles", text: "Who can read evidence, register models, approve policy and deploy. Today every action is a CLI command on a machine that holds the workspace." },
  { title: "Single sign-on", text: "SAML or OIDC through your identity provider. Not implemented." },
  { title: "Ledger sync", text: "One shared ledger for a team instead of one per workspace. Waits for the pilot to show what teams need." },
  { title: "Notifications", text: "Alerts when posture turns to fail, a policy changes or evidence goes stale." },
];

export default function Settings() {
  const { source } = useDataSource();
  return (
    <>
      <PageHeader engine="intelos" title="Settings" description="Organisation settings for the Studio itself. Most team features are designed but wait for the pilot." capabilities={["org"]} />
      <div className="grid gap-5 xl:grid-cols-[minmax(0,1fr)_380px]">
        <div className="grid gap-5 md:grid-cols-2">
          {PLANNED.map((p) => (
            <Panel key={p.title} title={p.title} actions={<MaturityBadge maturity="design-only" withHelp={false} />}>
              <p className="text-sm text-muted">{p.text}</p>
            </Panel>
          ))}
        </div>
        <div className="space-y-5">
          <Panel title="This Studio">
            <dl className="space-y-3">
              <Field label="Data source">{source === "demo" ? "Demonstration data" : "Live: your engines, read through the Studio server"}</Field>
              {source === "live" && <LiveBackend />}
              <Field label="Organisation">Northwind Freight <span className="text-xs text-faint">(demo organisation)</span></Field>
              <div className="min-w-0">
                <dt className="text-xs text-muted">Configured on the server with</dt>
                <dd className="mt-0.5">
                  <Mono className="text-xs leading-5 break-words text-ink-2">
                    INTELOS_API_URL, INTELOS_API_TOKEN, INTELOS_BIN, INTELOS_WORKSPACE, INTELOS_GATEWAY_URL, INTELOS_GATEWAY_TOKEN, NEURALSURGEON_URL, NEURALSURGEON_TOKEN, CODEPROOF_REPORT, AEGISQ_REPORT
                  </Mono>
                </dd>
              </div>
            </dl>
          </Panel>
          <Caveat>
            The Studio never changes the policy, registers models or approves anything. With the control API and its token configured, it can deploy and roll back an alias: <Mono className="text-xs">intelos api</Mono> applies the same evidence and policy checks as the CLI, refuses when they fail, and records each accepted change in the ledger. Everything else is a CLI command, so it is signed, recorded and reviewable.
          </Caveat>
        </div>
      </div>
    </>
  );
}

/** Which backend live mode reads through and whether it can write. Shows a host, never a credential. */
function LiveBackend() {
  const q = useStudio("backend");
  if (q.isLoading) return <Field label="Live backend">Checking…</Field>;
  const b = q.data?.data;
  if (!b) return <Field label="Live backend">{q.data?.note ?? (q.error ? String((q.error as Error).message) : "Unknown")}</Field>;
  return (
    <>
      <Field label="Live backend">
        <span data-testid="live-backend">
          {b.kind === "api" ? (
            <>
              Control API at <Mono>{b.apiHost}</Mono>
              {b.version && <span className="text-xs text-muted"> · intelos {b.version}</span>}
            </>
          ) : (
            <>CLI bridge{b.cliConfigured ? <span className="text-xs text-muted"> · INTELOS_BIN</span> : <span className="text-xs text-muted"> · not configured</span>}</>
          )}
        </span>
      </Field>
      {b.kind === "api" && (
        <Field label="API token">{b.tokenConfigured ? "Set on the Studio server (never sent to the browser)" : "Not set"}</Field>
      )}
      {b.workspace && <Field label="Workspace">{b.workspace}</Field>}
      <div className="min-w-0">
        <dt className="text-xs text-muted">Deploy and roll back</dt>
        <dd className="mt-0.5 text-sm text-ink" data-testid="writes-status">
          {b.writesEnabled ? "Enabled" : "Disabled"}
          <p className="mt-0.5 text-xs whitespace-normal text-muted">{b.writesReason}</p>
        </dd>
      </div>
    </>
  );
}
