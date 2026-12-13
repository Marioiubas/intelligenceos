"use client";
import { ArrowLeft, ArrowRight } from "lucide-react";
import Link from "next/link";
import { PageHeader } from "@/components/shell/page-header";
import { DesignBox, ReviewGated } from "@/components/security/review-gated";
import { Panel } from "@/components/ui/primitives";

const GATES = [
  { id: "P0a", name: "Design review", what: "A named human security reviewer reviews the privacy threat model, trust boundaries, fail-closed semantics and every cryptographic proposal at design level.", status: "not started" as const },
  { id: "P0b", name: "Implementation review", what: "An independent reviewer assesses the gateway code, parsers, identity and credential handling, and a deployed test system.", status: "not started" as const },
  { id: "G-CRYPTO", name: "Cryptographic review", what: "Pseudonymisation uses keyed constructions. They stay proposals until an independent cryptographer approves them.", status: "not started" as const },
];

export default function Gateway() {
  return (
    <>
      <Link href="/security" className="mb-3 inline-flex items-center gap-1 text-xs text-muted hover:text-ink">
        <ArrowLeft size={12} /> Security
      </Link>
      <PageHeader engine="aegisq" title="Privacy gateway" description="A proxy between your people, agents and external models that would decide what may leave, remove or pseudonymise sensitive values, and restore them in the answer." capabilities={["aq-gateway"]} />
      <ReviewGated capability="The AegisQ privacy gateway" summary="Today, data-class routing in the Intelligence OS gateway is what keeps restricted data on owned hardware; it is live and recorded in the evidence ledger." gates={GATES}>
        <Panel title="Request lifecycle, as designed" description="From privacy-architecture.md. Dashed boxes are designed, not built.">
          <div className="grid items-center gap-2 md:grid-cols-[1fr_auto_1fr_auto_1fr_auto_1fr]">
            <DesignBox title="Caller">Person, agent or tool call with an identity</DesignBox>
            <ArrowRight size={14} className="mx-auto hidden text-faint md:block" />
            <DesignBox title="Classify and decide">Data class, egress policy, fail closed on error</DesignBox>
            <ArrowRight size={14} className="mx-auto hidden text-faint md:block" />
            <DesignBox title="Pseudonymise">Replace sensitive values with keyed tokens (G-CRYPTO)</DesignBox>
            <ArrowRight size={14} className="mx-auto hidden text-faint md:block" />
            <DesignBox title="External model">Over hybrid post-quantum TLS where offered</DesignBox>
          </div>
          <div className="mt-6 grid gap-3 md:grid-cols-3">
            <DesignBox title="Rehydration">Restore values in the answer only for the caller who sent them</DesignBox>
            <DesignBox title="Decision record">Every allow or deny written to the audit ledger</DesignBox>
            <DesignBox title="Credential brokering">The caller never holds the provider key</DesignBox>
          </div>
          <div className="mt-6 rounded-control border border-line bg-sunken/40 px-3 py-2.5 text-sm text-ink-2">
            <div className="font-medium">What would be configurable here</div>
            <p className="mt-1 text-muted">Egress rules per data class, detectors and their thresholds, which fields to pseudonymise, and the response when a rule fails. These controls are shown in the design documents and deliberately not rendered as working settings.</p>
          </div>
        </Panel>
      </ReviewGated>
    </>
  );
}
