# Threat model: gateway, evaluations and ledger

Scope: `intelos serve`, `intelos api`, `intelos eval`, `intelos deploy`, and the ledger they write to. The CodeProof adapter's threats are in [INTEGRATION_SPEC.md](INTEGRATION_SPEC.md) §6.

## Assets

1. **Request content.** Prompts and completions, some of them restricted data.
2. **Provider API keys.**
3. **The routing policy:** data classes, locations, and which models may serve which task.
4. **Evidence:** evaluations and deployments, which decide what the policy allows.
5. **The audit trail.**

## What the gateway guarantees

| Threat | Mitigation | Test |
|---|---|---|
| Restricted data is sent to an external API | The data class allows only certain locations. A request that forces an external model gets `403 policy_denied`, and the refusal is audited. | `tests/platform.rs` gateway policy test |
| A model with no evidence serves a task | Task requests need a passing, fresh evaluation of the same pinned weights, over the whole dataset. Otherwise they are refused (fail closed). | router unit tests, `tests/platform.rs`, `tests/evidence_decisions*.rs` |
| The gateway cannot read its ledger, so it misses a failed or expired evaluation | It re-reads the evidence every 5 s. After three refreshes without a good reading (15 s) it refuses every request with `503 evidence_unavailable`, until it can read again. | `tests/evidence_decisions*.rs` |
| The ledger cannot be written, so requests leave no trace | The decision to send a request is recorded *before* it is sent. If that fails, nothing is sent and the answer is `503 audit_unavailable` (see "When the ledger fails" below). | `tests/evidence_decisions*.rs` |
| Evidence changes between checking a deployment and recording it | `deploy`, `rollback` and `promote` record in one transaction with a check for newer evaluations, deployments, training runs and policy approvals. If there is one, the decision is made again, up to three times, and then refused. | `ledger.rs` unit test, `tests/evidence_decisions.rs` |
| A rollback undoes a deployment that the operator never saw | The record names the deployment it replaces, and a repeated check never moves on to another one. A caller can name the deployment to undo (`--undo SEQ`, `{"undo": SEQ}`); another one in force is then a refusal. | `tests/evidence_decisions*.rs` |
| A clock that was ahead keeps evidence fresh | With `max_age`, a record more than 5 minutes in the future is stale. | `posture.rs` unit test, `tests/evidence_decisions.rs` |
| Bound inputs cannot be read, and count as unchanged | A bound repository that is here but whose `HEAD` cannot be read, and a binding of a wrong shape, are stale. | `posture.rs` unit tests, `tests/evidence_decisions.rs` |
| A check that passed before fails now, for the same report | The result of `check-proof`, and NeuralSurgeon's `--fail-on`, are part of a record's identity, so the new result is recorded and counts. So does a result that was seen before and comes back: only the newest record can make a reading a repetition. The same holds for a Sandbox audit chain that no longer verifies. | `ledger.rs` unit tests, `tests/evidence_decisions*.rs` |
| Evaluation on a swapped dataset | `dataset_sha256` is pinned in `intelos.toml`, and evaluation refuses a mismatch. The evaluation binds the file digest, so later edits make it stale. | `tests/platform.rs` pinned dataset |
| Weights swapped after evaluation | The model's `sha256` pin is part of its identity. `intelos models --hash` checks it. | manual: `models --hash` |
| Client steals the provider key | The client's `Authorization` header is never forwarded. Provider keys are read from the gateway's own environment. | `tests/platform.rs` |
| Unauthenticated network access | `serve` refuses a non-loopback listen address unless `gateway.token_env` is set. Tokens are compared in constant time. | `tests/platform.rs` public listen |
| Owned traffic leaks through an HTTP proxy | Clients for loopback providers ignore proxy settings. | `provider.rs` unit test |
| Audit trail leaks content | Audit records hold class, model, location, decision, token counts, latency and cost. They hold no text and no hash of the text, since a hash of a short prompt can be brute-forced. | `tests/platform.rs` no content leak; checked again in the real demo |
| The policy is edited to send restricted data to a new external provider | The gateway refuses to start unless the newest `policy_approval` matches the policy digest; with `--policy-key` the approval must be signed by a trusted Ed25519 key that is not read from `intelos.toml`. Evaluations and deployments record the digest they ran under. | `tests/platform.rs` approved signed policy |
| A fine-tune is evaluated on data it was trained on | `intelos train` refuses training data that shares an input or id with the evaluation set. | `train.rs` unit test, `tests/platform.rs` |
| A worse or merely lucky fine-tune replaces the deployed model | `promote` needs a significant paired improvement on the same items, against an evaluation of the weights the deployed model uses now under the task's current definition, and the training run that produced exactly the candidate's pinned weights. `deploy` and `rollback` need that training run too. | `train.rs` unit tests, `tests/platform.rs`, `tests/evidence_decisions_more.rs` |
| A mesh worker evaluates different weights or a different dataset | Each shard reports the dataset digest and, with `INTELOS_WEIGHTS_ROOT`, the weights digest; the merge refuses a mismatch. A missing shard is inconclusive. | `tests/platform.rs` mesh test |
| A gateway client changes deployments | Deployment changes are only on the separate control API (`intelos api`), with its own operator token (`INTELOS_API_TOKEN`). Without the token it is read-only; it refuses a non-loopback address or a token under 16 characters. | `tests/platform.rs` api tests |
| The control API bypasses the deployment checks | API writes call the same code as `intelos deploy`/`rollback` (`control.rs`), re-read `intelos.toml` per request, and need the approved policy. Waivers, `promote` and policy approval are not exposed. Refusals record nothing. | `tests/platform.rs` api deploy test |
| An agent contract is loosened so a misbehaving agent passes | Contracts live under `[[agents]]` in `intelos.toml` and are part of the approved policy digest; raising a `max` or dropping a contract needs a new approval. Each `agent_contract` record binds the agent config and traces file, so editing either makes it stale. | `tests/cli.rs` agent contract tests, `policy.rs` unit test |
| Audit records edited after the fact | Hash-chained ledger; SQLite triggers block UPDATE/DELETE; `intelos verify`. A rewritten or truncated chain is found only with `--expect-head` and a head hash kept elsewhere. | `ledger.rs` tests, `tests/cli.rs` |
| An old pass is used after the task's bar, metric, prompt or dataset pin changed, even with the new policy approved | Each evaluation records the task definition it ran under. Routing and deployment refuse it when the task now says something else. Records from before 2026-12-28 hold no system prompt or `max_tokens`, so a change of those two is not seen for them. | `tests/platform.rs` pass does not outlive the task |
| The weights file is replaced after the evaluation, under an unchanged pin | `deploy`, `rollback` and `promote` hash the file again. If it is not on this machine they cannot, and the deployment records `weights_sha256: null`. What a model server has loaded is not checked. | same test; for `promote` and `rollback`, `tests/evidence_decisions_more.rs` |

## When the ledger fails

The gateway **refuses rather than serves without a record**, by decision of the owner (2026-12-31). An audit trail with silent gaps cannot show what was sent where, which is what it is for.

- For each request that a model may serve, a `routing_decision` record (class, task, model, location) is written first, then the request is sent, then an `inference` record with the outcome (status, tokens, latency) follows. If the first write fails, nothing is sent to the model. Both have the same `request_id`. A refusal has only the `inference` record.
- **A full disk stops the gateway.** That is the price: with a full disk, or a locked or damaged ledger, it answers 503 until the ledger works again. Monitor free space. It then resumes by itself. Each routed request also costs a second small write.
- If only the *second* write fails, the client still gets the answer. The decision is in the ledger; its outcome is not. A `routing_decision` without an `inference` record of the same `request_id` means: sent, or about to be sent, outcome unknown. The same is left behind when the gateway is killed or the client goes away while the model answers. `intelos usage` counts each request once, and shows these as `without_outcome` (`outcome_unknown` in `by_decision`); a request that is still running is among them.
- A request that the policy refuses stays refused, also if that refusal cannot be recorded.
- `GET /healthz` says `"status": "degraded"` and which of `ledger.read` and `ledger.write` fails. `ledger.unwritten` counts the records lost since the gateway started: `decisions` (not sent), `refusals`, and `outcomes` (sent and answered, outcome not recorded). The HTTP status stays 200 (the process is alive), so monitor the `status` field, and treat a slow or missing answer as a failure: while another program holds the ledger's write lock, requests wait for it one after another, about 5 seconds each, and `/healthz` waits with them. `ledger.write` is what the last request saw.
- A log that cannot be written (standard error on the same full disk) changes no answer; its lines are lost.

## What it does not guarantee

- **The gateway reads training runs only through deployments.** `deploy`, `rollback` and `promote` check that a training run made a fine-tune's weights. A request that names the model itself, or `auto`, needs only its evaluation.
- **A partial evaluation from another tool is recognised only if it says so**, with `detail.result.n` smaller than `detail.dataset.n`. Otherwise its status is believed.
- **The gateway is not a network boundary.** Code that calls `api.openai.com` directly bypasses it. Pair it with egress firewall rules that allow external AI hosts only from the gateway machine.
- **The data class is declared, not detected.** A client that labels restricted data as `public` is believed. Content classification (DLP) is not implemented. Set the default class (`confidential`) so that forgetting the header is safe.
- **`owned` is a label.** Intelligence OS trusts the configuration's claim that a provider runs on owned hardware. A misconfigured `base_url` defeats the policy. Remote owned providers should use TLS on a private network.
- **Policy approval is only as strong as its keys.** Without `--policy-key`, anyone with write access to the workspace can run `policy approve`, and the approval only records who they said they were. With keys, the trust root is the signing key and whoever controls the gateway's start command (which lists trusted keys). There is no multi-party approval or key rotation yet.
- **The policy is checked when the gateway starts.** A gateway that is already running keeps the policy it started with; restart it to pick up a change.
- **A mesh worker is trusted to report what it ran.** The weights digest and the build (git commit) are reported by the worker itself; a compromised worker can lie. The build check catches honest mistakes, such as a worker built from an older commit, not a hostile one. ComputeMesh does not yet isolate jobs from each other (no cgroups, see ROADMAP).
- **Evaluation measures the dataset, not the world.** A passing evaluation means that the model clears the bar on these items, at this confidence. A dataset that does not represent production traffic produces a misleading pass.
- **Agent traces are taken as recorded.** `intelos agent check` judges the runs it is given. Whoever produces the traces file can omit runs or write a clean one; the record binds the file's digest, not its truth. Tool arguments and side effects are not checked. Have a harness you control record the runs, and keep `min_trials` high enough that a few runs are not enough to pass.
- **A ledger file that is replaced or truncated** is detected only if the head hash is kept elsewhere and checked with `--expect-head` (see [ARCHITECTURE.md](ARCHITECTURE.md)).
- **No rate limiting or per-client quotas yet.**
- **The control API token is one shared operator credential**, not a user identity. `x-intelos-actor` is recorded as `declared_actor`, a label the client asserted. Per-user identity (OIDC) and roles are not implemented; put the API behind your own access control if more than one person operates it.
- **AegisQ is not involved yet.** Post-quantum transport and envelope encryption for confidential providers are roadmap items. AegisQ itself has had no independent review.
