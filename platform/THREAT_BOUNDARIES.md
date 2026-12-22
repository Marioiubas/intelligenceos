# Noetform threat boundaries: Alpha 001

**Scope:** what each component trusts, what it enforces, and where a boundary is only claimed.
**Revisions:** as pinned in `noetform.lock.yaml`.
**Evidence tags:**
- **[tested]**: exercised in this campaign;
- **[src]**: read in source;
- **[docs]**: stated only in documentation.

## Trust zones

```
 operator (human)                      approves policy, deploys, holds keys
   │
   ▼
 IntelligenceOS control plane          ledger (local hash chain), gateway, control API
   │  routes by data class + evaluation evidence
   ├──► model servers (llama.cpp)       "owned" location: this host
   ├──► ComputeMesh coordinator ──► workers (separate OS users)
   │                                     └─► Sandbox broker (isolation)    [unmerged in ComputeMesh]
   ├──◄ evidence: NeuralSurgeon runs, CodeProof reports, Sandbox evidence, AegisQ reports
   └──► Studio (browser) via control API (bearer token)
```

## Boundaries

| # | Boundary | What enforces it | Status | Evidence |
|---|---|---|---|---|
| B1 | Data class → provider location | intelos router: a data class may go only to the locations the approved policy allows; `restricted` defaults to owned | **enforced** | [tested] The pilot routes `restricted` requests to owned models only. A substituted policy is not served (acceptance case `policy-substitution`) |
| B2 | Only evaluated models serve a task | `require_evaluation`; `deploy` requires a current passing evaluation | **enforced** | [tested] The broken control was refused; deployment was refused after the dataset changed (`stale-evidence`) and after the weights pin changed (`wrong-model-identity`) |
| B3 | Model identity | sha256 pin of the weights file (`models --hash`); `eval --mesh` shards report the digest of their weights | **enforced for weights only** | [tested] The serving template, sampling settings and the server binary are not part of the identity. The pilot pins the template outside intelos |
| B4 | Evidence integrity | SHA-256 hash chain in `ledger.db`; `intelos verify` | **tamper-evident, not tamper-proof** | [tested] An edited record fails `verify` (`invalid-artifact`). Anyone with write access can rebuild the whole chain. There is no signature and no external anchor |
| B5 | Policy approval | an approval record of the policy digest. With `--policy-key`, the gateway accepts only an Ed25519-signed approval | **enforced when keys are used** | [src] The pilot used an unsigned approval, labelled as an automated runner, not a person |
| B6 | Gateway credentials | provider keys come from env vars held by the gateway; client `Authorization` headers are never forwarded | **enforced** | [src] gateway.rs. The pilot has no external provider, so no key was present |
| B7 | Control API | bearer token of at least 16 characters; loopback by default | **enforced** | [src] [tested earlier, PR #6] |
| B8 | Worker identity | ComputeMesh: TLS with a pinned coordinator fingerprint, plus per-worker bearer tokens | **weak** | [src] Hardware is self-reported. There is no attestation and no client certificate, so a stolen token impersonates a worker |
| B9 | Task execution on workers | ComputeMesh runs tasks as the worker's OS user | **process-level only** | [tested] The workers ran as `cmw1`/`cmw2`. Without the (unmerged) broker backend there is no sandbox, and the task can do anything that user can |
| B10 | Isolated execution | Sandbox broker: bwrap, user/network namespaces, seccomp, Landlock; refuses if a required layer is missing | **enforced, fail-closed** | [tested] With bwrap hidden: exit 125, state `refused`, workload not run. There is no silent native fallback in ComputeMesh's broker backend [src, unmerged]. Shared kernel; per-process rlimits only; no GPU limits |
| B11 | Sandbox evidence authenticity | `broker.evidence/v1` | **self-reported** | [src] Unsigned, no chain head; `audit.verified` is the broker's own claim. intelos PR #7 trusts that flag |
| B12 | Agent tool use | `intelos agent check` contracts over recorded runs; Sandbox MCP `tools.allow` / `tools.approve` | **checked after the fact (intelos); enforced at runtime (Sandbox)** | [tested] A forbidden tool call fails the check. Nothing connects the two yet |
| B13 | Release acceptance | CodeProof gate with policy digest, protected paths and approvals | **optional pins** | [src] Without `--policy-digest` and `--diff` the gate only warns. Key roles wait for 0.33 |
| B14 | Privacy (DLP, pseudonymisation, vault) | AegisQ design | **not implemented** | [docs] Review-gated; no code exists. Nothing in Alpha 001 may claim data-loss prevention |
| B15 | Training data vs evaluation data | `intelos train` refuses overlapping inputs or ids | **enforced** | [tested] The pilot's 400 training rows were checked against the 120 evaluation items |

## Known gaps, ranked

1. **No independent party in the loop.**
   - The implementing agent wrote the acceptance suite and ran it.
   - The agent can also edit the policy and approve it (unsigned), and can rebuild the ledger.
   - What is needed:
     - acceptance contracts and signing keys held by someone else;
     - a signed policy approval (`--policy-key`);
     - an external anchor for the ledger head.
2. **Unsigned evidence everywhere except CodeProof.** That covers the intelos ledger, Sandbox evidence and the ComputeMesh results.
3. **Worker identity is a bearer token** (B8), and **task isolation on workers is unmerged** (B9).
4. **Model identity covers weights only** (B3). A malicious template or sampling change is invisible to the pin.
5. **No data-loss prevention** (B14). `restricted` routing keeps data on owned hardware. It does not inspect or redact anything.

## Rules this campaign followed

- No review, signature or approval was recorded in a human's name.
  - The pilot's policy approval says "automated agent; not a human review".
- No AegisQ review-gated capability is used or claimed.
- No security-sensitive branch was merged.
- No credentials appear in the repository or the results.
  - ComputeMesh tokens are not logged by `mesh.sh`.
