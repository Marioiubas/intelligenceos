# Restrictive composition contract (AegisQ, Sandbox, IntelligenceOS)

Status: **proposed, unreviewed, synthetic only.**
- Version `contracts.restrictive-composition/v0`.
- Agent-written on 2026-12-20 from the owner's decisions of that day.
- It takes effect only after **joint review by both authorities** (AegisQ and Sandbox). That review is recorded by their owners, not here.
- Nothing in it is a production interface. It grants nothing to real data and makes no security claim beyond what its tests check.

## 1. Ownership (owner decision, 2026-12-20)

| Concern | Owner |
|---|---|
| Runtime network egress enforcement, credential brokering | Sandbox |
| Data classification, data-policy decisions, transformation semantics, cryptographic policy | AegisQ |
| Cryptographic key custody | AegisQ or an external KMS |
| Orchestrating the request (routing, retries, reroutes, fallbacks, relocation) | IntelligenceOS |
| The semantic decision and the mapping that exports restrictions from it | AegisQ |
| `broker.restrictions/v2` and its enforcement semantics | Sandbox (ADR-058) |
| This shared contract | Joint: AegisQ and Sandbox, filed here |

AegisQ's proposed gateway integrates with Sandbox. It does not duplicate Sandbox's network or credential broker. Production cryptographic keys are never distributed to the general-purpose ComputeMesh worker pool.

## 2. Composition rules

1. **Permissions intersect.** A request may do only what every authority allows: Sandbox policy, organization policy, the task's grants, AegisQ's decision.
2. **Mandatory obligations accumulate by union.** Each authority's obligations stay attached. No layer, reroute, fallback, retry or relocation removes one.
3. **Missing, incompatible or unverifiable requirements deny.** This includes:
   - an obligation nobody can discharge;
   - evidence that is required but absent;
   - a decision that cannot be mapped;
   - an authority that cannot be reached.
4. **No component overrides another mandatory authority's denial.** An `allow-with-transform` outcome is not executable merely because it is an allow. Its obligations must be met and verified first.

## 3. Two kinds of restriction

- **Workload-persistent restrictions** bind every request of a workload, whatever its destination:
  - the destinations the workload may reach at all;
  - the weakest isolation tier it may run at.

  They travel with the workload to any host (`broker exec` `restrictions`, `persistent`).
- **Request-specific data obligations** bind one request's data: transforms per data part and category, and the classification or transformation evidence required. They come in two forms:
  - **destination-bound:** they apply when the data goes to a named destination (`destinations`);
  - **request-bound:** they apply wherever the data goes (`request.obligations`, `request.evidence`).

  Only the request carries request-bound obligations. A host-wide overlay may not.

## 4. Reroutes, fallbacks and relocation

A reroute does **not** remove the original destination's protections. This matches AegisQ (FORMAL_POLICY_SPEC S-10.2, invariant I-24): a rerouted request carries its target's decision and the transform obligations of its original destination.

IntelligenceOS must do the following:
1. When it reroutes a request, or falls back to another destination or provider, name every destination the request was bound for in `request.rerouted_from`, in the restrictions the request carries. Use exact canonical hosts.
2. Carry the request's restrictions unchanged to every retry and every relocated attempt.
3. Treat a broker refusal or a `transform_required` denial as final for that request. It must not try another route to get around it.

Sandbox (ADR-058, `Overlay::carry_reroutes`):
- If the host overlay or the request's own restrictions bind obligations or evidence to a host in `rerouted_from`, the request is obligated wherever it goes.
- Matching is by host, wildcards included, and ignores ports.
- Since the broker cannot discharge those obligations, every destination is denied.

The broker cannot link a connection to data meant for another destination. A reroute that is not declared is therefore a breach of this contract by the orchestrator, not something the broker detects.

## 5. What is available today

| Piece | State |
|---|---|
| AegisQ offline decision format (`aegisq policy decide`/`test` JSON, with per-part `obligations`) | Experimental, unreviewed. Usable for synthetic integration design only. |
| AegisQ to `broker.restrictions/v2` export mapping | Not built. Overlays are hand-written static files. |
| `broker.restrictions/v2`, `stage: static`, `data: synthetic` | Built on the Sandbox side (ADR-058, proposal until CI). |
| Production decision interface | Does not exist |
| Actual payload transformation enforcement | Does not exist; gated by AegisQ P0a and G-CRYPTO |
| Authenticated transformation evidence | Does not exist; gated by G-CRYPTO |

So **every obligated request is denied** until those requirements can be verified. AegisQ's P0a, P0b, G-SEC and G-CRYPTO gates and Sandbox's invariants are preserved. Nothing here authorizes gateway, transformation, signing or vault work.

## 6. Future fulfilment evidence (requirements only)

No format is defined. A future format, which needs G-CRYPTO review before anything signs or verifies it, must bind all of these:
- the exact request (a request identity unique to one attempt chain);
- the identity of every data part it covers;
- the input digest and output digest of each transformed part;
- the policy digest the decision was made under;
- the **final** destination, after every reroute and fallback;
- the complete set of obligations that applied (the union of section 4).

Evidence that is missing one of these, or that names a different request, part, digest, policy or destination, or a smaller obligation set, must deny. Today Sandbox refuses any overlay that presents fulfilment evidence at all.

## 7. Negative fixtures

`fixtures/*.json` are static and synthetic. Each has:
- the restrictions involved, in `broker.restrictions/v2` shape (hand-written);
- the orchestration events;
- the expected decision.

Every one expects a **deny**. `tests/contracts.rs` checks that every fixture is synthetic and static, and expects a deny with a stated reason.

| Fixture | Case | Expected |
|---|---|---|
| `reroute.json` | Rerouted away from an obligated destination to an unobligated one | deny `transform_required` at every destination |
| `fallback.json` | Provider fallback from a destination whose protection is a wildcard entry | deny `transform_required` |
| `relocation.json` | A rerouted request relocated to a host with no overlay | deny `transform_required`: it carries its own restrictions |
| `missing-evidence.json` | The destination requires transformation evidence; none is presented | deny `transform_required` |
| `mismatched-payload.json` | Claimed fulfilment whose output digest and destination differ from the request | refused as malformed (`invalid_request`); no evidence field is accepted |
| `undeclared-reroute.json` | The orchestrator reroutes without `rerouted_from` | contract violation; the restrictions must name it, and the fixture records the required correction |

The Sandbox tests implement the same cases:
- `policy::restrictions::v2::tests::{a_reroute_keeps_the_original_destinations_protections, a_fallback_keeps_the_original_destinations_protections, request_obligations_and_missing_evidence_deny_every_destination, claimed_fulfilment_and_malformed_requests_are_refused}`
- `m5_composition::a_rerouted_request_keeps_its_protections_on_any_host`

On 2026-12-20 the fixtures were also fed to Sandbox's v2 parser at `812a933` (branch `phase4-restrictive-composition`), outside CI. That run was agent-made and is not a review. The results:
- Every fixture's overlays parse, except `mismatched-payload.json`, which is refused for its `fulfilment` field.
- Each listed attempt gets the expected `transform_required`.
- The undeclared reroute is allowed by the broker, which is the residual that section 4 assigns to the orchestrator.
