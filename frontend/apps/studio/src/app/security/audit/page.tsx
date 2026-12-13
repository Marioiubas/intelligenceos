"use client";
import { ArrowLeft } from "lucide-react";
import Link from "next/link";
import { PageHeader } from "@/components/shell/page-header";
import { DesignBox, ReviewGated } from "@/components/security/review-gated";
import { Panel } from "@/components/ui/primitives";

const GATES = [
  { id: "P0a", name: "Design review", what: "Human review of what the ledger records, who holds the checkpoint key, and what it can and cannot prove.", status: "not started" as const },
  { id: "G-CRYPTO", name: "Cryptographic review", what: "Keyed tags, hash chaining, signed checkpoints and external anchoring are proposals until an independent cryptographer approves them.", status: "not started" as const },
];

export default function AuditLedger() {
  return (
    <>
      <Link href="/security" className="mb-3 inline-flex items-center gap-1 text-xs text-muted hover:text-ink">
        <ArrowLeft size={12} /> Security
      </Link>
      <PageHeader engine="aegisq" title="Signed audit ledger" description="A record of every gateway decision that a third party could verify without seeing the data: keyed tags instead of contents, a hash chain, and checkpoints signed by a key the customer holds." capabilities={["aq-ledger"]} />
      <ReviewGated
        capability="The AegisQ signed audit ledger"
        summary={
          <>
            It is different from the Intelligence OS <Link href="/ledger" className="underline">evidence ledger</Link>, which is live: a hash-chained record of evaluations, deployments and policy approvals that <code className="font-mono text-xs">intelos verify</code> recomputes.
          </>
        }
        gates={GATES}
      >
        <Panel title="Construction, as designed" description="From vault-and-ledger.md, part 2. Dashed boxes are designed, not built.">
          <div className="grid gap-3 md:grid-cols-2">
            <DesignBox title="Decision record">Who, which policy, allow or deny, data class; never the content</DesignBox>
            <DesignBox title="Keyed tags">Let an auditor match records to a known value without a dictionary of all values (G-CRYPTO)</DesignBox>
            <DesignBox title="Hash chaining">Each record commits to the previous one, so removal or reordering shows</DesignBox>
            <DesignBox title="Signed checkpoints">Periodic signatures by a key the customer holds (G-CRYPTO)</DesignBox>
            <DesignBox title="External anchoring">Optional publication of checkpoints outside the customer&apos;s control</DesignBox>
            <DesignBox title="Retention and erasure">Erasing a person&apos;s data without breaking verification of the rest</DesignBox>
          </div>
          <p className="mt-5 text-sm text-muted">The design states what the ledger would not prove: that a request was handled correctly, only that the recorded decision was not altered afterwards.</p>
        </Panel>
      </ReviewGated>
    </>
  );
}
