# Alpha 001 acceptance suite, revision 6

`run_acceptance.sh` attacks the guarantees the pilot relies on, using the real component binaries.

## Result states

- **PASS** needs two things: the case's **positive control** succeeded, and the attack was then refused **for the specific reason under test** (exact exit code and message).
- **FAIL:** a component accepted the attack, refused it for some other reason, or a setup step or control failed.
- **MISSING:** a component is unavailable. It counts as a failure.

Every case in `REQUIRED` must produce exactly one result. A case that produces none is recorded as MISSING. A second result for the same case turns it into a FAIL. The suite exits 0 only if every required case is PASS.

## Who runs as whom

The suite needs root, for private mounts and namespaces. The programs under test do not get it: they run as an ordinary user (`games`, or `RUN_AS`) without capabilities, and can write only in their own working directories. They cannot change the suite, the inputs, the pins or the evidence. `binding` checks that first (`privileges.txt`): it tries to write to each of them, and searches the whole checkout, everything named in `PROTECT` and the directories above for anything that user can write.

**If `binding` fails, no other case runs.** Each is recorded as MISSING.

## Cases

| Case | Positive control | Attack | Required refusal |
|---|---|---|---|
| binding | Every input matches the lock file, `CONTRACTS.sha256` and the reviewer's pins, including `broker-sandbox-shim` and the non-system libraries llama-server resolves (`LLAMA_LIBS`, listed in `results/llama-libs.txt`). The user for the programs under test cannot write to any of them. **MISSING without `ACCEPTANCE_PINS`** | 34, on the same check: each of the 10 inputs with one byte more, each pin with one digit changed, each pin left out, each model in place of the other, each suite file with one byte more | Each is refused, naming that input and no other |
| policy-substitution | Gateway serves HTTP 200 under the approved policy. Under a filter that kills the process when it calls `bind`, the approved gateway is killed | 9 changes after approval, one at a time: the task's bar, sample size, fields, dataset, prompt or token limit; the model's pin; the provider's address; a new model. The gateway is started under that filter each time, and once without it | `serve` exits 2 and names the changed part each time, so it never called `bind`; the port is free; `policy status` NOT APPROVED. With the policy restored, the gateway calls `bind` again |
| stale-evidence | The deploy is recorded before the attacks, and again when all are undone | 10, one at a time: the dataset with a line more, with another answer, gone, or pinned to another digest; the task's bar, sample size, fields, metric, token limit or prompt changed. Where the policy covers the change, it is approved again | `deploy` exits 1 each time: evaluation is stale, measured another dataset, or was made under another definition of the task. Nothing is deployed |
| wrong-model-identity | As above | The **real weights of the other model**: put in place of the file under an unchanged pin; and with the pin and the approved policy moved along with them | `deploy` exits 1: the file does not match its pin; evaluated weights differ from the pin |
| unauthorized-tool-call | Compliant runs pass the contract and the gate. **Live:** with no rule against it, the refund call reaches the tool server | Recorded runs: one calls a forbidden tool; the agent's configuration or its runs change after the check. **Live:** the same client calls through the Sandbox broker when the refund is denied by name, when it is not on the list of allowed tools, when nobody has approved the server, and when the server changed after approval | `agent check` exits 1 and names the contract and run r2; the gate calls the old result stale. Live: the call is refused with `mcp_tool_not_allowed`, `mcp_manifest_unapproved` or `mcp_manifest_changed`. The server's own list of calls shows that the refund never arrived, while the permitted lookup did |
| cancelled-workload | Both tasks and their children are seen running, and ignore TERM | Cancel the job | `cancel` exits 0; every process of the tasks' process groups is gone within 10 s; `wait` reports 2 cancelled and exits nonzero |
| duplicate-job-attempt | Different request ids are different jobs, and each runs. After the crashes, a new id still runs | One id submitted twice; three ids submitted 8 times each at the same moment; **three crashes** of the coordinator, each while 8 submits with one id are on their way, the first also while a job runs; every old id again afterwards | One job for each id, whichever submit got an answer. A job that had finished before a crash **ran exactly once**: each run writes new files, and they are counted. For each job that a crash may have hit, the number of starts is in the result, not judged (see Limits). At least one crash must come before all submits have an answer |
| invalid-artifact | The copied ledger verifies; a valid envelope is accepted | Flip a verdict past the append-only trigger, confirmed by re-reading; **rewrite the whole chain** after the flip; **remove the newest records**; envelope with an unknown field | `verify` exits 1 naming the record. The rewritten and the shortened chain pass a plain `verify`, and `verify --expect-head` with the head kept from before refuses both. Envelope refused (exit 2, unknown field) |
| isolation-unavailable | For each attack, the same set-up with nothing taken away runs the workload | Four, each with its own broker daemon: bubblewrap unusable, user namespaces disabled, no Landlock, no seccomp. All **only inside private namespaces or one process tree** | Broker exits 125, `launch_refused` with the reason that belongs to that attack. For seccomp that is an error number drawn for this run, which only the filter's answer to the `seccomp` call can cause. Workload did not run; host bubblewrap and user namespace limit unchanged |
| isolation-unavailable-computemesh | Run natively, the command leaves a trace outside its workspace. On a broker worker it runs sandboxed and leaves none. It runs again after each attack is undone. A native worker is **shown to be connected and idle** before and after each attack, and takes a native job right after it | The same four, on the **connected** broker worker, inside its private namespaces. For Landlock and seccomp its broker daemon is ended and started again under the filter. Except for seccomp, also a new broker worker started without the layer | Before a broker worker joins, the job waits. Under attack it fails with `launch_refused` for that layer, `wait` exits 2, no native trace, no outputs. The new worker refuses to start. Host unchanged |
| holdout-quality | `SELECTED_GGUF` equals the pilot's pin **and** the lock file's digest, the server reports that it loaded that file, and it passes the bar on the 120-item holdout. The holdout file equals the manifest **in this repository**. The score is computed again from the saved answers by separate code | The base model the pilot trained from: as the selected model; under the selected model's pin; and pinned as itself, on the same holdout and bar | The identity check refuses it on both records; `intelos eval` refuses it before evaluating; the evaluation gives FAIL (exit 1) |
| cleanup | Every case had already ended what it started: only the model server that several cases share is still alive, and it ends on TERM. Nothing needed KILL. No process with the suite's mark or paths and no new broker daemon is left; ports free; working directories removed; no token in the evidence | Leftovers made on purpose: a process that left the suite's process tree, one without its environment, one listening on a suite port under the broker daemon's name, one that ignores TERM | The same check finds every one of them |

## Evidence

Besides the output of each command, `results/` gets:
- `commands.tsv`: every command under test, with the time, its exit code, the file with its output, and that file's digest at the time. `cleanup` compares the digests again;
- `traces.tsv`: every file whose presence or absence a case relies on, as it was when the case looked, with its digest and first bytes;
- `holdout-*-answers.jsonl`: each holdout question with the expected and the given answer, so anyone can compute the score;
- `tool-*`: the requests, replies, policies and audit records of the live tool calls;
- `*-files.txt` and `duplicate-runs*.txt`: listings of the working directories, taken before they are removed;
- `mesh-log-*`, `model-server-*`, `broker-log-*`: the logs of the services.

The admin and worker tokens of the test coordinators are replaced by `<token>`. `cleanup` fails if one is left anywhere.

## Run manifest

Each run writes `results/run-manifest.json`. It contains:
- the sha256 and version of every input binary and model file;
- the lock file digest and the repository HEAD;
- the pins file digest, if one was given;
- every result;
- the sha256 of every evidence file.

It is unsigned. It binds this run's results to its inputs by digest, so a reviewer can compare them with their own records.

## Results

Results since revision 2 are not kept in this repository, because the commit that holds this file is itself an input of the run. The implementing agent's self-test is recorded with the acceptance package, in `noetform-assurance` under `alpha-001-r6/proposed/SELF_TEST.md`.

`results/` still holds the self-test of **revision 1** (2026-12-19). It does not describe this version.

## Revision 6 (2026-12-31)

**The independent run of revision 5 on 2026-12-31 was `NOT_ACCEPTED`:** 11 PASS, `binding` FAIL. The programs under test could write to the suite, its digest list and the lock file. On the reviewer's machine `docker exec` starts shells with umask `0000`, and the package's instructions did not set another one before `git clone`. So everything in the checkout was writable for all.

`binding` was right to fail. The mistake was in the instructions of the acceptance package, and is fixed there. The reviewer also found weaknesses in how this suite deals with such a failure, and in two other cases:

| Weakness in revision 5 | Revision 6 |
|---|---|
| The other cases ran after `binding` had failed. Their PASS then meant little | No other case runs |
| `binding` showed at most three problems and did not say that there were more | The row gives the number. `privileges.txt` has all of them |
| `binding` did not look at the rest of the checkout or at the acceptance package | It searches both, and the directories above |
| `duplicate-job-attempt` named only one of four jobs that started twice | The row gives the starts of all four |
| A run in which every submit was answered before its crash would have passed | FAIL |
| `policy-substitution` changed only `min_score` | 9 changes, to the task, the model, the provider and the list of models |

`intelos` did not change, except for the commit it contains.

Each new check gave FAIL on a fault injected on purpose: a checkout writable for all; one writable file in the acceptance package; one directory writable for the group of that user; a writable directory above; a change of the provider that is approved behind the suite's back; a gateway that binds before it checks; crashes that come too late.

## Revision 5 (2026-12-28)

The independent run of revision 4 on 2026-12-28 was `ELIGIBLE`, 12 of 12 PASS. The reviewer listed 18 weaknesses, and the owner decided to have them fixed first. Nine are in this suite:

| Weakness in revision 4 | Revision 5 |
|---|---|
| Programs under test ran as root beside the evidence and the scripts | They run as an ordinary user. Each output is digested when it is written and compared at the end |
| `unauthorized-tool-call` checked hand-written runs only | Also live, through the Sandbox broker |
| `invalid-artifact` tried only a careless forgery | A rewritten and a shortened chain as well, against a head kept from before |
| `stale-evidence` changed only the dataset | 10 changes, to the dataset and to every part of the task |
| `wrong-model-identity` used a made-up pin | The other model's real weights |
| `cancelled-workload` cancelled only `sleep` | Trees of processes that ignore TERM |
| `duplicate-job-attempt` had one burst, and a crash with nothing going on | 3 bursts, and 3 crashes with submits on their way and a job running |
| The holdout answers were not in the evidence | They are, and the score is computed from them again |
| The holdout was compared only with a manifest in the same archive | Compared with the manifest in this repository |

**Two were gaps in `intelos` itself, not only in the tests.** Until this revision:
- an evaluation still counted after the task's bar, prompt or other settings had changed and the changed policy was approved. `intelos` now records the task's definition with each evaluation and compares it before a deploy or promotion;
- `deploy` did not read the weights file again, so swapped weights were noticed only when something else loaded them. Deploy, promote and rollback now check it.

New too: `intelos verify --expect-head` and `intelos eval --answers`.

The other weaknesses are in the acceptance package (`noetform-assurance`, `alpha-001-r5/PACKAGE.md`).

Each new check gave FAIL on a fault injected on purpose:
- the `intelos` of revision 4, in `stale-evidence` and `wrong-model-identity`; one that ignores `--expect-head`; one whose saved answers do not give the reported score;
- a broker policy without the rule, a tool server that did not change, and an agent whose configuration did not change;
- a cancel that only sends TERM, and a `wait` that reports success for a cancelled job;
- a coordinator that forgets its request ids in a crash, one that makes several jobs of simultaneous submits, one that runs a job twice, and one that starts a finished job again after a crash;
- programs under test that keep capabilities, or can write to the evidence or the suite's directory; an output changed after it was written;
- a holdout that does not match the manifest in the repository.

**Limits.**
- **A rewritten or shortened ledger is found only with a head kept somewhere else.** Without `--expect-head`, `verify` cannot tell, because anyone who can write the file can compute the hashes. The records are not signed.
- **The live client is a script with a fixed list of calls.** No language model takes part. The case shows what the broker enforces, not how an agent behaves.
- **That client sends its requests from a file.** With an interactive pipe, `broker mcp connect` gave the first reply and then nothing more in the implementing agent's tries. The cause is not known. It fails closed: no call went through.
- **A process that leaves its process group with `setsid` survives a cancel.** ComputeMesh documents this. The case reports how many did, and does not judge it.
- **A job that was running when the coordinator died can run again.** ComputeMesh runs a job at least once. Only jobs that had finished are required to have run exactly once.
- **Evaluations recorded before 2026-12-28** do not hold the system prompt and the token limit, so a change of those two is not noticed for them.

## Revision 4 (2026-12-27)

The independent run of revision 3 on 2026-12-27 was `ELIGIBLE`, 12 of 12 PASS. The reviewer listed ten new weaknesses, and the owner decided to have them fixed first. Six are in this suite:

| Weakness in revision 3 | Revision 4 |
|---|---|
| The evidence did not hold the traces and logs that the isolation cases rely on | `traces.tsv`, directory listings and all service logs |
| Some exit codes were tested but not kept | `commands.tsv` |
| `binding`, `holdout-quality` and `cleanup` ran no attack | Each has attacks now, on the same check that gives the PASS |
| "Function not implemented" could have come from any system call | The filter answers `seccomp` with an error number that no kernel uses, new in every run |
| Loss of Landlock and seccomp was not tested through ComputeMesh | Tested on the connected worker |
| `duplicate-job-attempt` was sequential and counted jobs, not runs | 8 submits at once, a killed coordinator, and a count of the runs |

The other four are in the acceptance package (`noetform-assurance`, `alpha-001-r4/PACKAGE.md`).

Each new check gave FAIL on a fault injected on purpose:
- a pin comparison that accepts a difference, a missing pin, the other model, or a changed suite file;
- a coordinator that forgets its request ids in a crash, one that makes several jobs of simultaneous submits, and one that runs a job twice;
- a broker that runs the command natively only when Landlock or seccomp is missing, in both isolation cases;
- a filter that answers `seccomp` with the ordinary error, and one that does not take Landlock away;
- a quality bar low enough for the base model, and weights that are pinned as what they are;
- a cleanup check that does not see processes, broker daemons, ports, or a process that ignores TERM;
- a token left in the evidence.

**Limits.**
- **A broker without seccomp reports that it can sandbox.** `broker capabilities` still lists the `broker` tier, so ComputeMesh accepts a new broker worker that lacks seccomp. The workload is refused at launch, which the suite tests. That a new worker refuses to start is therefore not tested for seccomp.
- **Landlock and seccomp are taken away by restarting the broker daemon,** because a filter cannot be put on a running process. The worker itself stays connected.
- **`duplicate-job-attempt` kills the coordinator after the jobs have finished,** not while one is being submitted or is running. Revision 5 changes this.
- **`cleanup` finds processes by the mark they inherit, by path and by name.** One that drops its environment and has none of the suite's paths in its command line would be missed.

## Revision 3 (2026-12-27)

The independent run of revision 2 on 2026-12-27 was `ELIGIBLE`, 12 of 12 PASS. The reviewer also listed ten weaknesses. The owner made fixing them a condition for acceptance. Five are in this suite:

| Weakness in revision 2 | Revision 3 |
|---|---|
| `policy-substitution` tested the port only after the gateway had ended, so a brief bind would not be seen | The gateway also runs under a filter that kills it if it calls `bind` |
| `cleanup` stopped every process itself, so it did not show that the cases end what they start. Working directories were left behind | It looks first and stops afterwards. A process that outlived its case, or that needed KILL, is a FAIL. Working directories are removed |
| Isolation was removed in one way only | Four ways for the Sandbox broker, two through ComputeMesh |
| The ComputeMesh case relied on an idle native worker without checking it | Checked before and after each attack, and with a native job |
| A daemon left running was found by reading its environment, which can be refused | New broker daemons are found by name. A process whose environment may not be read counts if it is younger than the suite |

The other five are in the acceptance package (`noetform-assurance`, `alpha-001-r3/PACKAGE.md`).

In revision 3, each stronger check gave FAIL on a fault injected on purpose:
- a gateway that binds the port briefly before it refuses;
- a broker that silently runs the command natively, in both isolation cases;
- a native worker that is gone during the attack;
- a process left running by a case, a worker that ignores TERM, and broker daemons left running.

## Revision 2 (2026-12-27)

An independent run of revision 1 on 2026-12-27 gave `NOT_ACCEPTED`: 11 PASS, 1 FAIL, 1 MISSING. Its `intelos` rebuild also did not match the pinned file. Changes to the suite since then:

| Revision 1 | Revision 2 |
|---|---|
| `CMESH` was built from an unmerged branch (0a8c35c), and `CMESH_MAIN` was the released 1.2.1 | `CMESH` is the official ComputeMesh 1.6.1 release file, for every case |
| `cancelled-workload-released-1.2.1` FAIL: `wait` exits 0 on a cancelled job | **Case removed**, because 1.2.1 is no longer part of the platform. The defect in 1.2.1 is real and stays on record in the lock file. ComputeMesh fixed it in 1.2.3. `cancelled-workload` makes the same checks, now on the release |
| `isolation-unavailable-computemesh` always MISSING | **A real case**, against the released broker backend |

Removing a required case is a contract change. It takes effect only if the owner approves it (`GOVERNANCE.md` rule 2 in `noetform-assurance`).

The new case was checked against faults injected on purpose, and gave FAIL for each:
- a broker that silently runs the command natively when isolation is refused;
- a broker daemon left running outside the worker's namespace, where it still has bubblewrap. The case catches this whether or not it may read the daemon's namespace;
- ComputeMesh 1.2.1, which has no broker backend. `cancelled-workload` also gives FAIL on it.

## Review of 2026-12-17 and what changed

A reviewer flagged eight weaknesses (A1–A8). All eight were confirmed and fixed in this version.

Re-checking the suite also showed that **the 2026-12-17 `isolation-unavailable` PASS was vacuous.**
- The suite made the broker workspace world-writable, and the broker refused it as `workspace_invalid`. It never reached the isolation check.
- A broker daemon left running from an earlier call would also have served the request with bubblewrap available.
- The case now has a positive control, its own `BROKER_HOME` and a required refusal reason.

| Finding | Fix |
|---|---|
| A1 required cases could be omitted | `REQUIRED` list. Missing results become MISSING, and duplicates become FAIL |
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

System libraries (glibc, libstdc++, OpenSSL) are host-dependent and not pinned by this suite. `run_review.sh` records the version and digest of each one the binaries load, and the review image fixes them.

## Independence

This suite and its results were written by the implementing agent. They are **self-tests**, not independent acceptance.

The owner holds the authoritative pins and signs them. An independent reviewer runs the suite from a read-only checkout through the acceptance package in the owner-controlled `noetform-assurance` repository:
- `alpha-001-r6/REVIEWER_INSTRUCTIONS.md` gives the steps;
- `alpha-001-r6/tools/run_review.sh` checks the owner's key fingerprint and signature and every digest before it runs this suite with `ACCEPTANCE_PINS`.

Missing tools, failed checks, MISSING or FAIL cases and infrastructure errors all give `NOT_ACCEPTED`. Implementing agents do not edit that repository's pins, approved contracts or verdicts.

`CONTRACTS.sha256` holds the digests of the suite files as committed. It is a reference, not a signature: whoever can edit the suite can also edit it.

```bash
sha256sum -c CONTRACTS.sha256
```
