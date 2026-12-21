# Authority composition contract (AegisQ, Sandbox, IntelligenceOS, CodeProof)

Status: **proposed, unreviewed, synthetic only.**
- Version `contracts.authority-composition/v0`.
- Agent-written on 2026-12-21, from the owners' decisions recorded in AegisQ's `docs/NOETFORM_INTEGRATION_SPEC.md` (sections 2 and 3, invariants N-1 to N-13) and in `../restrictive-composition/README.md`.
- It takes effect only after **joint review by the authorities it names**. Their owners record that review; it is not recorded here.
- Nothing in it is a production interface. Nothing in `src/` composes decisions. It grants nothing to real data and makes no security claim beyond what its tests check.

Companion to `../restrictive-composition`. That contract covers what Sandbox enforces (`broker.restrictions/v2` overlays). This one covers how the orchestrator combines the decisions of every mandatory authority into one effective decision for one action.

## 1. Ownership

| Concern | Owner |
|---|---|
| Data classification, data-policy decisions, transformation obligations, cryptographic policy | AegisQ |
| Runtime enforcement, egress, credential brokering | Sandbox |
| Orchestration (routing, reroutes, fallbacks, retries) and this shared contract's home | IntelligenceOS |
| Acceptance verification | CodeProof |
| The contract's content | Joint: the authorities it names |

## 2. Authorities

For each kind of action, these are the mandatory authorities. Every one of them must answer for the action's **final** destination.

| Action `kind` | Mandatory authorities | Advisory (never authorize) |
|---|---|---|
| `data-egress` | `aegisq`, `sandbox`, `intelligenceos-route` | CodeProof verdicts, AegisQ evidence envelopes |
| `release-acceptance` | `codeproof`, `intelligenceos-deployment` | AegisQ reports, evidence envelopes |

An answer from any other authority, or an answer that is not a decision (`kind: "evidence-envelope"`), is ignored by the composition. It cannot allow anything, and it does not stand in for a missing decision (N-10).

## 3. Lattice

From least to most restrictive: `allow`, `allow-with-obligations`, `undecided`, `deny`. An outcome that cannot be mapped is a deny.

| Authority | `allow` | `allow-with-obligations` | `undecided` | `deny` |
|---|---|---|---|---|
| `aegisq` (its decision JSON) | `allow` with no obligation, mode `fail-closed` or `transform` | `allow-with-transform` (per-part transform obligations) or `reroute` (`reroute_to`), same modes | none | `deny`; **any decision in mode `observe` or `warn`** (relaxed, N-6) |
| `sandbox` (`result`, `mode`) | `Allow` in `Enforce` | none | none | `Deny`; any result in `Record`, `Shadow` or `Audit` |
| `intelligenceos-route` | `routed: true` | `routed: true` with `restrict_destinations` or `require_evidence` | none | `403 policy_denied` |
| `codeproof` (`verdict`) | `Accept` | none | `Escalate` | `Block` |
| `intelligenceos-deployment` | `deployable: true` | none | none | `deployable: false` |

`restrict_destinations` and `require_evidence` on the router are proposed here. IntelligenceOS has no obligation-carrying outcome today.

## 4. Composition rules

For one action, the composer reads every answer of a mandatory authority at a destination of the action's chain: the original destination and every reroute or fallback target. The answers for the final destination must include every mandatory authority.

1. **Every mandatory authority answers** for the final destination. Missing: `missing:<authority>@<destination>`. Answered with any status other than `answered` (timeout, unreachable, malformed): `unanswered:…`. A contract version other than v0: `unknown-version:…`.
2. **Pinned policy.** Each answer's `policy_digest` must equal the digest pinned for that authority in `pinned_policies`. Otherwise: `stale-policy:…`. The answer is not read further.
3. **Deny precedence.** Each answer is mapped into the lattice. `deny` gives `denied:…`, and `undecided` gives `undecided:…`. A deny at **any** destination of the chain is final for the action. A fallback or reroute cannot route around it (N-1, restrictive-composition section 4.3). No other answer lifts it.
4. **Obligations accumulate by union** over every answer at every destination of the chain (N-3, N-5). Each obligation names the authority it comes from and the destination it was decided at. Nothing removes one.
5. **Conflicts deny.** One final destination must meet every `destination-only` obligation and equal every `reroute` target. If none can: `obligation-conflict`. Fulfilment is not checked then.
6. **Obligations must be fulfilled and verified** before execution (N-3, N-4):
   - A `reroute` is fulfilled when the final destination is its target. Otherwise: `reroute-not-followed:<target>`.
   - A `transform` on part *p* of kind *k* needs a fulfilment claim for that part and kind. No claim: `unfulfilled:part<p>:<k>`. The claim must bind all of the following:
     - the action's `request`;
     - the policy digest pinned for the obligation's authority;
     - the final destination;
     - an input and an output digest;
     - every transform obligation of the action.

     A claim missing any of these: `mismatched:part<p>:<k>`. A claim whose `authentication` the contract does not recognise: `unauthenticated:part<p>:<k>`.
   - An `evidence` obligation has no fulfilment format: `unfulfilled:evidence:<name>`.
7. **Decision.** `allow` and executable only when no reason was recorded. Otherwise `deny`, not executable.

**No authentication is recognised in v0.** No fulfilment evidence format is approved. Signing or verifying one is G-CRYPTO work for AegisQ, and AegisQ's P0a and G-SEC gates apply to any transformation enforcement. So **every obligated action is denied** under v0. The only executable fixture is one with no obligation.

## 5. Fixture format

Each `fixtures/*.json` file is static and synthetic:

- **`action`:** `kind`, `request` (a synthetic request identity), the original `destination`, and the number of data `parts`.
- **`pinned_policies`:** the policy digest pinned for each authority.
- **`events`:** the orchestration steps: `route`, then any `reroute` or `fallback` with `from` and `to`. The last step's destination is final.
- **`answers`:** one per authority and destination. Each has:
  - `authority`, `contract`, `status`, `destination` and `policy_digest`;
  - the authority's `native` outcome.

  AegisQ's `native` is a decision of AegisQ's experimental engine, copied unchanged from the pinned file named in `source`: repository, commit, file, SHA-256 and case. AegisQ's own test (`crates/aegisq-cli/tests/noetform_contract.rs`) keeps that file equal to the engine's output, byte for byte. Sandbox, router, CodeProof and deployment answers are hand-written in the shape section 3 assumes.
- **`fulfilment`:** claimed fulfilment, in the shape section 4 rule 6 reads.
- **`expected`:** `decision`, `executable`, `reasons` (as a set) and the effective `obligations` (as a set).

## 6. Fixtures

| Fixture | Case | Expected |
|---|---|---|
| `all-allow.json` | Every mandatory authority allows, enforced, under its pinned policy, with no obligation | allow, executable |
| `deny-precedence-aegisq.json` | AegisQ denies; Sandbox, the router and an advisory CodeProof Accept allow | deny |
| `deny-precedence-sandbox.json` | Sandbox denies; AegisQ and the router allow | deny |
| `deny-not-routed-around.json` | AegisQ denies at the first destination; the orchestrator falls back to a destination where all allow | deny |
| `relaxed-modes.json` | AegisQ in observe mode and Sandbox in Record mode | deny, both |
| `missing-decision.json` | Sandbox did not answer | deny |
| `unreachable-authority.json` | Sandbox timed out | deny |
| `unknown-version.json` | AegisQ answered in an unknown contract version | deny |
| `unmappable-outcome.json` | Sandbox answered with an outcome the lattice cannot map | deny |
| `stale-policy-digest.json` | AegisQ decided under a policy other than the pinned one | deny |
| `conflicting-authorities.json` | AegisQ reroutes to the internal model; the router restricts the request to the EU provider | deny, conflict |
| `reroute-decided-afresh.json` | Rerouted, but Sandbox and the router answered only for the original destination | deny, missing |
| `reroute-keeps-obligations.json` | A redaction obligation at the original destination survives the reroute | deny, unfulfilled |
| `obligation-preservation.json` | Obligations from AegisQ and from the router: the union of both | deny, unfulfilled |
| `partial-transformation.json` | Two parts must be redacted; a claim covers part 0 only | deny |
| `unverifiable-evidence.json` | A claim covers every obligation and binds correctly, but nothing authenticates it | deny |
| `evidence-mismatch.json` | A claim binds another destination and policy | deny |
| `evidence-is-not-authorization.json` | A passing AegisQ evidence envelope instead of an AegisQ decision | deny, missing |
| `escalate-is-undecided.json` | Release acceptance: CodeProof escalates | deny |

## 7. Tests

`tests/authority_composition.rs` holds a reference composer written from this README. It checks the following:
- Every fixture is synthetic, versioned and documented.
- Every AegisQ answer comes from one pinned AegisQ revision.
- The composer reproduces every fixture's expected decision, reasons and obligations.
- As negative controls, twelve deliberately flawed composers each disagree with at least one fixture, and each flaw that loosens a decision makes some deny fixture executable. The flaws:
  - ignore a missing authority;
  - let the least restrictive answer win;
  - trust relaxed modes;
  - skip the digest check;
  - keep only the first answer's obligations;
  - read only the final destination;
  - execute obligated decisions;
  - skip evidence bindings;
  - let evidence for one part cover another;
  - skip conflicts;
  - count evidence as a decision;
  - skip versions.

The test does not check that the hand-written Sandbox, router or CodeProof answers match what those components emit. No component emits this contract today.

## 8. Open questions for the owners

1. **Lattice ownership.** Who owns the common lattice (section 3)? It is still unnamed in AegisQ's integration specification, section 8.
2. **AegisQ `warn` mode.** AegisQ's integration specification, section 3, lists `warn` under allow with obligations. This contract maps it to deny, as a relaxed mode (N-6). That is more restrictive. The owners should confirm it or change one of the two documents.
3. **Policy digest.** AegisQ's decision JSON carries no policy digest of its own. Its `policy test` output records the policy's SHA-256 next to the decisions. A production answer would need the digest inside the decision (AegisQ code review AQ-04, gated).
4. **Router obligations.** `restrict_destinations` and `require_evidence` are proposals. IntelligenceOS decides whether its route policy carries obligations at all.
