# Migrating to ComputeMesh 1.3 (`computemesh.cli/v1`)

This change ([#16](https://github.com/Marioiubas/intelligenceos/pull/16)) rewrites the ComputeMesh adapter behind `intelos mesh` and `intelos eval --mesh`. Read this before you upgrade if a script, CI job or gate depends on either command, or reads `computemesh` records from the ledger.

In short:

- intelos needs **ComputeMesh 1.3.0 or later** for conclusive evidence.
- `intelos mesh` now **exits with its verdict** (0 / 1 / 3), not with `cmesh`'s exit code.
- A PASS needs much more than exit 0.

The full rules are in [ARCHITECTURE.md §3](ARCHITECTURE.md#3-adapters) (ComputeMesh row and the details under it).

## 1. Requirement: ComputeMesh 1.3.0+ with `computemesh.cli/v1`

intelos reads the versioned JSON that `cmesh … --json` prints from ComputeMesh 1.3.0 on. That output is:

- one document on one line;
- `"schema": "computemesh.cli/v1"`;
- a `kind` (`submitted` for `submit`, `job` for `wait`);
- the job's `state`, `finished`, `durable` and task counts.

The 1.3.0 release candidates (`1.3.0-rc.N`) print the same schema and are accepted. intelos does not compare version numbers. What it checks is the `schema` field: any `computemesh.cli/v1` document is read, and any other schema is refused.

What is refused, and why:

- **Pre-1.3 JSON.** The unversioned `{id, state}` JSON of the pre-1.3 `claude/intelos-integration` branch has no `schema` field. It also carries no `finished`, `durable` or task counts. Without those, a document cannot show that a job really finished and was durably recorded, so intelos does not read it. A document with another schema, such as a future `computemesh.cli/v2`, is refused for the same reason: it is a contract intelos has not been reviewed against.
- **ComputeMesh 1.2.x.** Released 1.2.x versions (1.2.3 and earlier) have no `--json` at all, and reject it as a usage error. What you get depends on the command:
  - `intelos mesh -- submit --json --wait …` records INCONCLUSIVE, saying that exit 2 with no document is a usage error or a `cmesh` older than 1.3.
  - `intelos eval --mesh` refuses to run and records nothing.
  - `intelos mesh` **without** `--json` still works on 1.2.x through the text path: it reads the `submitted job N` line and the job summary. Text output cannot show durability, so a **text success is always INCONCLUSIVE, never PASS**. A failed or cancelled summary is still FAIL.

## 2. Exit codes

### `intelos mesh`

| Case | Before #16 | After #16 |
|---|---|---|
| Recorded command (`submit --wait`, `wait`, `submit`), verdict `pass` or `info` | `cmesh`'s exit code | **0** |
| Recorded command, verdict `fail` | `cmesh`'s exit code (2 for a failed or cancelled job) | **1** |
| Recorded command, verdict `inconclusive` | `cmesh`'s exit code (could be 0, for example a text success or a 1.2.1 cancel) | **3** |
| intelos usage error, or the ledger cannot be written | 2 | 2 (nothing is reported as recorded) |
| Unrecorded command (for example `cmesh status`) | `cmesh`'s exit code | `cmesh`'s exit code, unchanged; this can be any code, 2 included |

For recorded commands, exit 2 is reserved for intelos's own usage and ledger errors. `cmesh`'s own exit code is not lost: every record keeps it in `detail.exit_code` (`null` if `cmesh` was killed by a signal).

Before #16, the verdict itself came from the exit code alone: 0 was `pass`, 2 was `fail`, anything else `inconclusive`. After #16, the exit code alone is never evidence (see §3).

### `intelos eval --mesh`

The codes are unchanged: 0 when the evaluation passes, 1 when it fails, 3 when it is inconclusive, 2 for an error with nothing recorded. What changed is what counts as conclusive:

- An evaluation is conclusive only if the ComputeMesh job would be a PASS for `intelos mesh` (§3) and `cmesh fetch` succeeded.
- Otherwise it is recorded as inconclusive (exit 3), with the reason under `limitations`.
- Output that is not exactly one usable `computemesh.cli/v1` document is refused: exit 2, nothing recorded. This covers empty output, several documents, another schema, a repeated key, bytes that are not UTF-8, and an interrupted `cmesh`.

### Plain `intelos mesh -- submit --wait` (no `--json`)

This now **exits 3 on success**, not 0, and records INCONCLUSIVE, because text output cannot show durability. Add `--json` (ComputeMesh 1.3+) to get PASS and exit 0. The same applies to `intelos mesh -- wait <id>` without `--json`.

### Migrating scripts

A caller that treated exit 0 as success:

```bash
# Before: exit 0 meant cmesh exited 0, which was taken as success.
intelos mesh --subject render -- submit --wait -r 1:300 -- render.sh {i} || exit 1

# After: add --json; exit 0 now means a recorded PASS. Text mode would exit 3.
intelos mesh --subject render -- submit --json --wait -r 1:300 -- render.sh {i} || exit 1
```

A caller that tested for `cmesh`'s 2 (failed or cancelled job):

```bash
# Before
intelos mesh -- wait --json "$JOB"; rc=$?
if [ "$rc" -eq 2 ]; then echo "job failed or was cancelled"; fi

# After: 1 is a failed or cancelled job, 3 is "no conclusive evidence",
# 2 is an intelos error (usage, ledger).
intelos mesh -- wait --json "$JOB"; rc=$?
case "$rc" in
  0) echo "pass" ;;
  1) echo "job failed or was cancelled" ;;
  3) echo "inconclusive: see the record's reasons" ;;
  *) echo "intelos error ($rc)"; exit "$rc" ;;
esac
```

A caller that really needs `cmesh`'s own code can read it from the newest record:

```bash
intelos log --source computemesh --format json -n 1 | jq '.[0].detail.exit_code'
```

Gates are affected too. `intelos gate -r computemesh/<subject>` reads the recorded verdict, so a text-mode success now leaves the gate **inconclusive** (exit 3) where it used to pass. Use `--json`.

## 3. What a PASS now requires

A `computemesh` record is PASS only with `--json`, when stdout holds exactly one `computemesh.cli/v1` document of the expected kind, about the expected job id, with all of the following:

- `state: "succeeded"`, `finished: true` and `durable: true`;
- **all six task counts present as non-negative integers**: `total`, `succeeded`, `failed`, `cancelled`, `pending`, `running` (IOS-CM-07). A missing, `null`, string, negative, fractional or float count is not a PASS;
- `succeeded == total` and `total > 0`: **a job with zero tasks is never a PASS**;
- `failed`, `cancelled`, `pending` and `running` all 0, and no `cancel_reason`;
- for `submit`, the document's `tasks` equal to `job.total`;
- `cmesh` exited 0 and was not interrupted;
- no key repeated anywhere in the document, and stdout valid UTF-8.

Anything else is INCONCLUSIVE with its reasons, except a finished `failed` or `cancelled` job, which is FAIL. A `failed` or `cancelled` job reported with exit 0 is FAIL and is also flagged as a protocol inconsistency, because ComputeMesh 1.3 exits 2 for those. The details are in [ARCHITECTURE.md §3](ARCHITECTURE.md#3-adapters).

## 4. Ledger record changes

There is no ledger schema migration. `computemesh` records are still kind `mesh_job`, and the new information goes into the free-form `detail` JSON.

**`intelos mesh` records (`detail`).**
- Kept: `args`, `job_id`, `tasks`, `exit_code`, `started_at`, `elapsed_s`, `stdout_tail`. `exit_code` is still `cmesh`'s own code, and it is now the only place that code appears (see §2).
- New:
  - `interface`: `json` or `text`;
  - `job_state`, `job_finished`, `job_durable`;
  - `json_problem`: why a document was not used;
  - `protocol_inconsistency`: for example, exit 0 for a cancelled job;
  - `reasons`: every reason the record is not a PASS.
- The title now reads `ComputeMesh <STATUS> · <subject> (job N, M tasks) · <what>`.

**`eval --mesh` records (`detail.execution.computemesh`).**
- Kept: `job`, `state`, `shards`, `worker_bin`.
- New: `finished`, `durable`, `exit_code`, `verdict` (the adapter's verdict for the job), `reasons`, `protocol_inconsistency`, and `fetch` (`{ok, exit_code[, error]}`, recorded even when every shard file arrived).

**Old entries still verify.** The ledger hash chain covers each record as stored and does not depend on which `detail` keys a record has. A ledger written by intelos before #16 passes `intelos verify` after the upgrade, and records written after the upgrade pass `verify` with the old binary. Old `computemesh` records keep the verdicts they were given (exit code only). They are not re-judged, so a reader that needs the new guarantees should check `detail.interface == "json"`; old records have no `interface` key.

## 5. Upgrade order and rollback

**Ship them together.** ComputeMesh 1.3.0 and #16 are released together. #16 is merged only with, or after, the ComputeMesh 1.3.0 release, never before.

**Upgrade ComputeMesh first, or at the same time:**

1. ComputeMesh coordinator, workers and the `cmesh` client that intelos runs (`cmesh` on the PATH, or `$INTELOS_CMESH`) to 1.3.0.
2. Then intelos with #16, and every worker's `intelos` if you use `--worker-bin installed`.
3. Update scripts that gate on `intelos mesh`'s exit code (§2), and add `--json` where a PASS is expected.

If intelos is upgraded first against a 1.2.x client:
- `--json` runs record INCONCLUSIVE;
- text runs record INCONCLUSIVE on success;
- `eval --mesh` refuses.

Nothing is recorded as a false PASS, but nothing passes either.

**Rolling back intelos** (to the version before #16), keeping ComputeMesh 1.3:
- `intelos mesh` goes back to judging by exit code alone and returning `cmesh`'s code.
- `intelos eval --mesh` stops working, because the old adapter cannot read `computemesh.cli/v1` and refuses ("did not report a job id").
- The ledger needs no change. Records written by the new version stay valid and keep their extra `detail` keys.

**Rolling back ComputeMesh** to 1.2.3 with the new intelos: see §1. Text mode still records FAIL for failed or cancelled jobs, but never PASS. Restore the 1.3.0 `cmesh` client to get PASS again.
