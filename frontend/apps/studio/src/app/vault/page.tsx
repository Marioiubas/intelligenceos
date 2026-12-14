"use client";
import { PageHeader } from "@/components/shell/page-header";
import { DesignBox, ReviewGated } from "@/components/security/review-gated";
import { Panel } from "@/components/ui/primitives";

const GATES = [
  { id: "P0a", name: "Design review", what: "Human review of custody threats, credential brokering and the vault's trust boundary.", status: "not started" as const },
  { id: "P0b", name: "Implementation review", what: "Independent review of the vault code, memory handling and credential access paths.", status: "not started" as const },
  { id: "G-CRYPTO", name: "Cryptographic review", what: "Envelope encryption, crypto-shredding and attestation-bound key release need independent approval before any code ships.", status: "not started" as const },
];

export default function Vault() {
  return (
    <>
      <PageHeader engine="aegisq" title="Vault" description="Custody for the credentials and keys your AI systems use: provider API keys brokered so callers never hold them, customer-managed keys through your existing KMS, and envelope encryption for datasets, weights and backups." capabilities={["aq-vault"]} />
      <ReviewGated
        capability="The AegisQ vault"
        summary="Until it exists, keep provider keys in your current secret manager. The Studio gateway (intelos) reads them from environment variables and never records them in the ledger."
        gates={GATES}
      >
        <Panel title="Scope, as designed" description="From vault-and-ledger.md, part 1. Dashed boxes are designed, not built. No keys or secrets are listed here, demo or otherwise.">
          <div className="grid gap-3 md:grid-cols-2">
            <DesignBox title="Credential brokering">Store provider keys; release them to the gateway per request, never to the caller</DesignBox>
            <DesignBox title="Rotation">Rotate brokered credentials without redeploying callers</DesignBox>
            <DesignBox title="Customer-managed keys">Use keys held in your cloud KMS or HSM rather than keys we hold</DesignBox>
            <DesignBox title="Envelope encryption">Datasets, model artefacts and backups under per-object data keys (G-CRYPTO)</DesignBox>
            <DesignBox title="Crypto-shredding">Destroy a key to make retained data unreadable when retention ends (G-CRYPTO)</DesignBox>
            <DesignBox title="Attestation-bound release">Release keys only to a verified confidential environment. Research (G-CRYPTO)</DesignBox>
          </div>
        </Panel>
      </ReviewGated>
    </>
  );
}
