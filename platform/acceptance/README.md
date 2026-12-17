# Alpha 001 acceptance suite

`run_acceptance.sh` attacks the guarantees the pilot relies on, using the real component binaries. Each case expects a refusal.

- **PASS:** the refusal was observed.
- **FAIL:** the component accepted something it should have refused.
- **MISSING:** the component under test is not available.

MISSING counts as a failure. The suite exits 1 unless every case passes. No case is skipped silently.

| Case | Attack | Expected refusal |
|---|---|---|
| stale-evidence | Change the evaluation dataset after a passing evaluation | `intelos deploy` refuses: evaluation is stale |
| wrong-model-identity | Re-pin the model to other weights, then re-approve the policy, so only the identity check is left | `intelos deploy` refuses: evaluated weights differ from the pin |
| policy-substitution | Edit `intelos.toml` after approval | `policy status` reports NOT APPROVED; the gateway does not serve |
| unauthorized-tool-call | An agent run calls a tool its contract does not allow | `intelos agent check` exits 1 and names the run |
| cancelled-workload | Cancel a running ComputeMesh job | `cmesh wait` exits nonzero; intelos records a failure |
| cancelled-workload-released-1.2.1 | The same against released ComputeMesh 1.2.1 | Same |
| duplicate-job-attempt | Submit twice with one request id | One job exists |
| invalid-artifact | Tamper with a ledger record past its append-only trigger; submit an envelope with an unknown field | `intelos verify` exits 1; the envelope is refused |
| isolation-unavailable | Hide bubblewrap from the Sandbox broker | Broker exits 125, state `refused`; the workload does not run |
| isolation-unavailable-computemesh | The same through ComputeMesh's broker backend | No native fallback |
| holdout-quality | Evaluate the selected weights on the 120-item holdout set, which played no part in selection | Lower bound ≥ 0.80 |

## Latest result

Run on 2026-12-17: **9 PASS, 1 FAIL, 1 MISSING; exit 1.** See `results/acceptance.tsv`.

- **FAIL `cancelled-workload-released-1.2.1`:** `cmesh wait` on a cancelled job exits 0 in released 1.2.1, so a script treats the cancellation as success. The alpha line (0a8c35c) exits 2.
- **MISSING `isolation-unavailable-computemesh`:** the ComputeMesh broker backend is the unmerged PR #9.

## Independence

This suite and its results were written by the same agent that built the pilot. They are **self-tests**, not independent acceptance.

For independent acceptance, someone other than the implementer must:
- review this directory;
- pin its digest (`CONTRACTS.sha256`, below) in a place the implementer cannot change;
- hold any signing keys;
- run the suite themselves.

`CONTRACTS.sha256` holds the digests of the suite files as committed. It is a reference for that reviewer, not a signature.

```bash
sha256sum -c CONTRACTS.sha256
```
