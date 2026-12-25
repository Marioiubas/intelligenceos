# Alpha 001 acceptance suite

`run_acceptance.sh` attacks the guarantees the pilot relies on, using the real component binaries.

## Result states

- **PASS** needs two things: the case's **positive control** succeeded, and the attack was then refused **for the specific reason under test** (exact exit code and message).
- **FAIL:** a component accepted the attack, refused it for some other reason, or a setup step or control failed.
- **MISSING:** a component is unavailable. It counts as a failure.

Every case in `REQUIRED` must produce exactly one result. A case that produces none is recorded as MISSING. A second result for the same case turns it into a FAIL. The suite exits 0 only if every required case is PASS.

## Cases

| Case | Positive control | Attack | Required refusal |
|---|---|---|---|
| binding | — | Inputs differ from the lock file, `CONTRACTS.sha256` or the reviewer's pins | Every input matches, including `broker-sandbox-shim` and the non-system libraries llama-server resolves (`LLAMA_LIBS`, listed in `results/llama-libs.txt`). **MISSING without `ACCEPTANCE_PINS`** |
| policy-substitution | Gateway serves HTTP 200 under the approved policy | Weaken the task's `min_score` after approval | `serve` exits 2 naming the changed task, never binds the port; `policy status` NOT APPROVED; approval returns when restored |
| stale-evidence | Deploy is recorded | Change the evaluated dataset | `deploy` exits 1: evaluation is stale, naming the file |
| wrong-model-identity | Deploy is recorded | Re-pin the model to other weights, re-approve the policy | `deploy` exits 1: evaluated weights differ from the pin |
| unauthorized-tool-call | Compliant runs pass the contract | One run calls a forbidden tool | `agent check` exits 1, names the contract and run r2 |
| cancelled-workload | Both tasks are seen running | Cancel the job | `cancel` exits 0; both task processes gone within 10 s; `wait` reports 2 cancelled and exits nonzero |
| cancelled-workload-released-1.2.1 | Same, on released 1.2.1 | Same | Same |
| duplicate-job-attempt | A different request id makes a new job | Submit twice with one request id | One job for the repeated id; 2 jobs in total |
| invalid-artifact | The copied ledger verifies; a valid envelope is accepted | Flip a verdict past the append-only trigger, confirmed by re-reading; envelope with an unknown field | `verify` exits 1 naming the record; envelope refused (exit 2, unknown field) |
| isolation-unavailable | The workload runs with bubblewrap available | bubblewrap made unusable **only inside a private mount namespace**, broker daemon started there | Broker exits 125, `launch_refused` for a required layer; workload did not run; host bubblewrap unchanged |
| isolation-unavailable-computemesh | — | The same through ComputeMesh | MISSING: broker backend unmerged (PR #9) |
| holdout-quality | — | Weights other than the selected candidate's | `SELECTED_GGUF` must equal the pilot's pin **and** the lock file's digest, then pass the bar on the 120-item holdout |
| cleanup | — | — | Every process the suite started has stopped, brokerd daemons included; all its ports are free |

## Run manifest

Each run writes `results/run-manifest.json`. It contains:
- the sha256 and version of every input binary and model file;
- the lock file digest and the repository HEAD;
- the pins file digest, if one was given;
- every result;
- the sha256 of every evidence file.

It is unsigned. It binds this run's results to its inputs by digest, so a reviewer can compare them with their own records.

## Latest result

Run on 2026-12-19 with the binding gaps below closed: **10 PASS, 1 FAIL, 2 MISSING; exit 1.** The result is unchanged from 2026-12-18. See `results/acceptance.tsv` and `results/run-manifest.json`.

- **FAIL `cancelled-workload-released-1.2.1`:** released ComputeMesh 1.2.1 exits 0 from `wait` on a cancelled job. The alpha line (0a8c35c) exits 2. Both kill the task processes.
- **MISSING `binding`:** no reviewer-held pins exist yet.
- **MISSING `isolation-unavailable-computemesh`:** the ComputeMesh broker backend is unmerged.

## Review of 2026-12-17 and what changed

A reviewer flagged eight weaknesses (A1–A8). All eight were confirmed and fixed in this version.

Re-checking the suite also showed that **the 2026-12-17 `isolation-unavailable` PASS was vacuous.**
- The suite made the broker workspace world-writable, and the broker refused it as `workspace_invalid`. It never reached the isolation check.
- A broker daemon left running from an earlier call would also have served the request with bubblewrap available.
- The case now has a positive control, its own `BROKER_HOME` and a required refusal reason.

| Finding | Fix |
|---|---|
| A1 required cases could be omitted | `REQUIRED` list. Missing results become MISSING, and duplicates become FAIL. The 1.2.1 case is MISSING without `CMESH_MAIN` |
| A2 any nonzero deploy exit accepted | Exit 1 and the specific `refused:` reason are required, after a control deploy that succeeds |
| A3 policy case passed if the server was down | The control must serve HTTP 200 first. The refusal must be `serve` exiting 2 for the named change, with the port never bound |
| A4 holdout did not check the selected digest | `SELECTED_GGUF` is compared with the pilot's pin and the lock file before evaluation |
| A5 host `/usr/bin/bwrap` was renamed | Hidden by a bind mount in a private mount namespace. The host digest is checked before and after |
| A6 weak process checks | Ports checked free before start; health checks; coordinator, tokens and worker join verified; task processes counted before and after cancel; a `cleanup` case; `fresh_ws` no longer runs in a subshell (it used to start a second model server) |
| A7 tamper may not have happened | The mutation is re-read and must change exactly one row. `verify` must name that record. Controls run first |
| A8 weak binding | `binding` case and `run-manifest.json`, with input digests checked against the lock file, `CONTRACTS.sha256` and reviewer pins |

## Packaging check of 2026-12-19

Building the independent acceptance package exposed two inputs that the A8 binding did not cover:
- **`broker-sandbox-shim`.** `brokerd` starts it from its own directory, and it runs inside the sandbox. It was never pinned. Without it, the isolation control cannot start the broker daemon.
- **llama-server's shared libraries.** llama-server is dynamically linked to `libllama`, `libggml` and others. Pinning the executable alone did not bind the code that serves the model.

Both are now pinned inputs:
- `BROKER_SHIM` is in the binding case, and `isolation-unavailable` is MISSING without the shim.
- `LLAMA_LIBS` is the digest of a list of the non-system libraries llama-server resolves (`sha256  soname`), saved as `results/llama-libs.txt`.

System libraries (glibc, libstdc++, OpenSSL) are host-dependent and not pinned. The reviewer's environment record lists their versions.

## Independence

This suite and its results were written by the implementing agent. They are **self-tests**, not independent acceptance.

The owner holds the authoritative pins and signs them. An independent reviewer runs the suite from a read-only checkout through the acceptance package in the owner-controlled `noetform-assurance` repository:
- `alpha-001/REVIEWER_INSTRUCTIONS.md` gives the steps;
- `alpha-001/tools/run_review.sh` checks the owner's signature and every digest before it runs this suite with `ACCEPTANCE_PINS`.

Missing tools, failed checks, MISSING or FAIL cases and infrastructure errors all give `NOT_ACCEPTED`. Implementing agents do not edit that repository's pins, approved contracts or verdicts.

`CONTRACTS.sha256` holds the digests of the suite files as committed. It is a reference, not a signature: whoever can edit the suite can also edit it.

```bash
sha256sum -c CONTRACTS.sha256
```
