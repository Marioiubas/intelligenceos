# Fault schedules against the real `intelos`

This folder runs small schedules of commands and faults against the unmodified program `intelos` of a pinned commit:
deployments, rollbacks, promotions, gates, the control API and the gateway. At a named read or write of the ledger it holds
or kills a program, or it makes the ledger unreadable or unwritable for a time, or it moves the clock. Then it looks at what
an operator and a client would see, and asks whether the rules of `docs/` held.

It is a tool for tests. Nothing in `src/` knows about it, and it changes no file outside this folder except its own workflow.

## What a result means, and what it does not

- A result is an **implementation test on one host**: this code, built here, did this. It is no observation of a system in
  use and no proof.
- No result accepts anything. It touches no acceptance contract and no release pin, and it is no record for the ledger.
- `known.json` holds what a model of the two commits predicts for each scenario. The model was written from the source and
  is a simulation. That a run agrees with it says that the two agree, and not that either is right.
- Nothing here says anything about speed. The time in a run is made up.
- The stand-in for the model server and the stand-in for `codeproof` are scripts of this folder. No real model, no real
  CodeProof, and no other engine takes part.

## Running it

```sh
H=harness/fault-schedule
$H/build.sh f9a021b /tmp/fs
python3 $H/harness.py run --build /tmp/fs --out /tmp/fs-runs --runs 3 --known $H/known.json $H/scenarios/*.json
python3 $H/harness.py check --build /tmp/fs --out /tmp/fs-check $H/scenarios/*.json
python3 $H/damaged.py --build /tmp/fs --out /tmp/fs-damaged $H/scenarios/*.json
```

It needs Linux on x86-64, Rust as in `ci.yml`, `gcc`, `git`, and Python 3.12 or newer with nothing but its standard library.
`build.sh` knows two commits: `209ae9f`, before the repairs of 2026-12-31, and `f9a021b`, with them. `damaged.py` needs the
second. `run` ends with 1 if a run differs from `known.json` or says nothing. A check that fails *as known* is no error.
`run --out DIR` leaves in `DIR`:

| Place | Content |
| --- | --- |
| `runs/NAME/N/log.jsonl` | everything that was seen, one line each |
| `runs/NAME/N/found.txt` | how the run ended, and which checks fail and why |
| `runs/NAME/N/workspace` | the workspace of the program, with its ledger |
| `observations/NAME.json` | all runs of a scenario in the format `chronos-observation/1` |

`harness.py judge --commit f9a021b SCENARIO LOG` reads one `log.jsonl` again.

What fails at the two commits, as `known.json` has it:

| Commit | Checks that fail in some scenario |
| --- | --- |
| `209ae9f` | all but `w4`, `w9`, `w10` and `w11` |
| `f9a021b` | `w1`, `w13` and `w18`, in one scenario each |

At `f9a021b` these are two promises that `docs/` does not make (`w13`, `w18`) and one gap (`w1`): the data of an evaluation can
change between the moment when a deployment looks at it and the moment when it is recorded.

## How a fault gets to its place

A scenario (`chronos-scenario/1`) names each fault by what it strikes: "command 6, just before its first `append`".
`points.c` is a small library that is loaded into the program before it starts (`LD_PRELOAD`). Each thread tells the harness
what it is about to ask of the system, and waits until it may go on: to open the configuration, the data or the ledger, to
start a program, to send or to answer, to lock the ledger. SQLite, which is a part of the program, reports the text of each
statement through its own tracing interface. So one thread runs at a time, and each step takes one tick. No function of
IntelligenceOS is replaced.

- A **pause** lets the other commands go on while this one stands still. A **kill** is a SIGKILL.
- While the ledger is **unreadable** or **unwritable**, the kernel refuses the lock that SQLite asks for, as a failing disk would.
- The **clock** of the programs is the harness's. The gateway reads its evidence again after five seconds. Nothing waits for
  that: the clock says that five seconds have passed.

The stand-in and the workspace are made from the commands of a scenario alone. They never learn of a fault.

A fault before `route`, `read-deployments`, `read-waiver` or `read-training` is refused: a step there leaves no trace that a
second look could confirm. So is everything else that `scenario.py` does not know.

## How it knows that the fault was there

`machine.py` finds the place by the text of SQL statements. `witness.py` is a second opinion that does not read them. From the
same log it looks only at files, locks, what was sent and answered, and the time that the program was given. If the two do
not agree, the run is inconclusive, and `run` ends with 1.

`harness.py check` tests this in three ways, and ends with 1 if one of them fails:

- For each command of each scenario, and each place that a fault can name there, the program runs with one more pause and with
  one more kill at that place. The witness has to confirm it. It has to object to the same log as soon as the fault is said to
  have been at any other place of that command.
- Each fault of each scenario is put somewhere else, or left out, while the log goes on saying what the scenario says. The
  witness has to object, unless the run shows that the fault did not strike, or nothing that anybody can see is different. These
  last ones are printed, and not hidden.
- Single lines of right logs are changed: the time of a record, a lock that failed.

What this cannot see:

- Whether `points.c` tells the truth. Both opinions rest on it.
- A safeguard that depends on real parallel work. One thread runs at a time.
- A disk that loses what it had confirmed, a full disk, a torn write, a loss of power.
- A step that nobody has named. A fault can be only where `scenario.py` has a word for it.

## The checks

They are read from the log and the ledger by `checks.py`, and each has one rule. What a record is worth is not what the program
wrote in it, but what the scenario made happen: an evaluation that was made to fail failed, whatever the ledger says.

| Check | What has to hold |
| --- | --- |
| `w1` | When a deployment is recorded, the newest evaluation of its model passes, is fresh, and is of the pinned weights |
| `w2` | However a fine-tune is deployed, its newest training run made the pinned weights, and passed or was waived |
| `w3` | A deployment is recorded only under the policy that was approved last |
| `w4` | While the gateway can read the ledger, it sends a request for a task only to a model whose newest evaluation, at most one refresh ago, passes and is of the pinned weights |
| `w5` | A request that was answered has a record |
| `w6` | Evidence that is missing, failed, outdated, from the future, or cannot be verified never makes a gate or a deployment pass, nor, as of the gateway's last refresh, a request |
| `w7` | When a report is read again, the result of this reading is what counts |
| `w8` | A deployment names the one that was in force when it was recorded |
| `w9` | A simulation never makes a gate without requirements, a deployment or a request pass, and never makes such a gate fail |
| `w10` | What was reported as recorded is in the ledger at the end, and each record follows the one before it |
| `w11` | A command that did not record says so and leaves no record, and the exit status agrees with the answer |
| `w12` | While the gateway cannot read the ledger, it sends no request on evidence that is three refreshes old |
| `w13` | A request that the policy refused has a record |
| `w14` | A request that was sent to a model has a record, also if nobody got the answer |
| `w15` | An evaluation on a part of the data allows no deployment and no request |
| `w16` | A promotion was compared with an evaluation of the weights that the model in use is pinned to |
| `w17` | A rollback that names a deployment undoes that one or none |
| `w18` | A rollback that names none undoes the deployment that its operator saw |

`w13`, `w18` and, before the repairs, `w7`, `w8`, `w12`, `w16` and `w17` are questions: at that commit no document promises
them.

## Does it notice when a safeguard is gone?

`damaged.py` takes 68 texts of the source, replaces one at a time, and runs all scenarios with the damaged program. It writes
`damaged.csv`: what was damaged, and which scenarios and checks noticed. A copy is caught if a run differs from `known.json`.
In most copies a check fails. In the others only the end of a command or a count is different. These are safeguards whose loss breaks none of
the rules above in a scenario that is here.

Four copies cannot be told from the whole program, because something else gives the same protection. `damaged.py` names it
for each. Where it is one other text, there is also a copy without both, and that one is caught.

**No copy covers these safeguards**, and no scenario tries them:

- the triggers that forbid to change or delete a record, and a ledger whose chain is broken before the program starts
- a record with a time that is no time
- classes of data and where a model runs: `confidential`, `location`, and the header that names the class
- names of aliases that are not valid or are the name of a model, and deployments without a task
- policies with signatures and keys
- findings or a status that NeuralSurgeon left out, and the reasons of a failed training other than its exit status
- tokens and who may use the API, the health pages, and answers that are streamed
- the limits on time and size of a request, and a model server that fails or does not answer
- two gateways at once

## Source

Written by an AI agent for the owner of this repository. 29 scenarios are copies from Chronos, with the digests that its
predictions name. 16 came with this harness, because the 29 left safeguards untouched: `compared-on-other-data`, `compared-with-a-part`, `compared-with-an-old-evaluation`, `evaluation-during-a-promotion`, `evaluation-while-a-promotion-looks`, `ledger-unreadable-for-long`, `promoted-fine-tune`, `promotion-after-an-edit`, `required-evidence-missing`, `rollback-after-an-edit`, `training-during-a-deploy`, `training-made-other-weights`, `two-api-deploys`, `two-api-rollbacks`, `two-sources-evaluate`, `waiver-refused`.
Their predictions were made by the same model, without a change to it, before they ran here.
