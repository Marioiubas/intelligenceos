"use client";
import { PageHeader } from "@/components/shell/page-header";
import { Field, Mono, Panel } from "@/components/ui/primitives";
import { Caveat, MaturityBadge } from "@/components/ui/status";
import { useDataSource } from "@/lib/data-source";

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
              <Field label="Data source">{source === "demo" ? "Demonstration data" : "Live: local engines through the Studio's read-only bridge"}</Field>
              <Field label="Organisation">Northwind Freight <span className="text-xs text-faint">(demo organisation)</span></Field>
              <Field label="Configured on the server with">
                <Mono className="text-xs leading-5 text-ink-2">
                  INTELOS_BIN, INTELOS_WORKSPACE, INTELOS_GATEWAY_URL, INTELOS_GATEWAY_TOKEN, NEURALSURGEON_URL, NEURALSURGEON_TOKEN, CODEPROOF_REPORT, AEGISQ_REPORT
                </Mono>
              </Field>
            </dl>
          </Panel>
          <Caveat>The Studio never writes the ledger or the policy. Anything that changes them is a CLI command, so it is signed, recorded and reviewable.</Caveat>
        </div>
      </div>
    </>
  );
}
