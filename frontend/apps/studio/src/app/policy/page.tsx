"use client";
import { EvidenceChip } from "@/components/evidence/evidence-inspector";
import { PageHeader } from "@/components/shell/page-header";
import { TomlView } from "@/components/ui/toml-view";
import { Code, Field, Mono, Panel } from "@/components/ui/primitives";
import { QueryView } from "@/components/ui/query-view";
import { Caveat, LocationTag, SourceStamp, VerdictBadge } from "@/components/ui/status";
import { short } from "@/lib/format";
import { useStudio } from "@/lib/hooks/use-studio";
import type { Location } from "@/lib/services/schemas";

const ALL: Location[] = ["owned", "confidential", "external"];

function ClassRow({ name, note }: { name: string; note: string }) {
  const q = useStudio("route", { data_class: name });
  const allowed = q.data?.data?.allowed_locations;
  return (
    <tr className="border-t border-line">
      <td className="py-3 pr-4 align-top">
        <div className="font-medium text-ink">{name}</div>
        <div className="text-xs text-muted">{note}</div>
      </td>
      {ALL.map((l) => (
        <td key={l} className="py-3 pr-4 align-top">
          {allowed ? allowed.includes(l) ? <LocationTag location={l} /> : <span className="text-xs text-faint">Never</span> : <span className="text-xs text-faint">…</span>}
        </td>
      ))}
    </tr>
  );
}

export default function Policy() {
  const status = useStudio("policy");
  const file = useStudio("policyFile");

  return (
    <>
      <PageHeader
        engine="intelos"
        title="Policy"
        description="One file decides which providers and models exist, which tasks they are measured on, and where each class of data may be sent. The gateway enforces it on every request and refuses to serve a changed policy until someone approves it."
        capabilities={["policy"]}
      />

      <div className="grid gap-5 xl:grid-cols-[minmax(0,1fr)_380px]">
        <div className="space-y-5">
          <Panel title="Where each class of data may go" description="Read from the routing engine, not from the file, so this is what the gateway will actually do." actions={<SourceStamp source={status.data?.source} />}>
            <div className="overflow-x-auto">
              <table className="w-full text-sm">
                <thead>
                  <tr className="text-left text-xs text-muted">
                    <th className="pb-2 font-normal">Class</th>
                    <th className="pb-2 font-normal">Your hardware</th>
                    <th className="pb-2 font-normal">Confidential provider</th>
                    <th className="pb-2 font-normal">External API</th>
                  </tr>
                </thead>
                <tbody>
                  <ClassRow name="public" note="Marketing copy, published docs" />
                  <ClassRow name="confidential" note="Default when a request names no class" />
                  <ClassRow name="restricted" note="Personal and payment data" />
                </tbody>
              </table>
            </div>
          </Panel>
          <Panel title="intelos.toml" flush actions={<SourceStamp source={file.data?.source} note={file.data?.note} />}>
            <QueryView query={file} unavailableTitle="Policy file not readable">
              {(toml) => <TomlView source={toml} className="max-h-[560px] rounded-none" />}
            </QueryView>
          </Panel>
        </div>

        <div className="space-y-5">
          <Panel title="Approval">
            <QueryView query={status}>
              {(p) => (
                <div className="space-y-4">
                  <VerdictBadge verdict={p.approved ? "pass" : "fail"} label={p.approved ? "Approved, gateway serving" : "Changed since approval, gateway refusing"} />
                  <dl className="space-y-3">
                    <Field label="Policy digest">
                      <Mono className="text-xs">{short(p.policy_sha256, 24)}</Mono>
                    </Field>
                    <Field label="Approved by">{p.signed_by ?? "—"}</Field>
                    <Field label="Approval record">{p.approval_seq ? <EvidenceChip seq={p.approval_seq} verdict="info" /> : "—"}</Field>
                    {p.reason && <Field label="Why it is not approved">{p.reason}</Field>}
                  </dl>
                </div>
              )}
            </QueryView>
          </Panel>
          <Panel title="Change the policy" description="Edits happen in the file, under version control. Approval is a signed record in the ledger.">
            <Code>{`$EDITOR intelos.toml\nintelos policy status\nintelos policy approve \\\n  --key ~/.intelos/approver.key \\\n  --by "<your name>" --note "<why>"`}</Code>
          </Panel>
          <Caveat>The Studio does not edit or approve the policy. Approval needs the approver&apos;s private key, which stays on their machine.</Caveat>
        </div>
      </div>
    </>
  );
}
