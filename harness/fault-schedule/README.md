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

It needs Linux on x86-64, Rust (the workflow pins 1.97.0), `gcc`, `git`, and Python 3.12 or newer with nothing but its standard library.
`build.sh` knows two commits: `209ae9f`, before the repairs of 2026-12-31, and `f9a021b`, with them. Build again
after a change of this folder: an observation names the harness that the build names, and `harness.py` refuses another one. `damaged.py` needs the
second. `run` ends with 1 if a run differs from `known.json` or says nothing. A check that fails *as known* is no error. A scenario that
`known.json` does not have, by name and digest, is refused. Without `--known` the runs of a scenario are compared with each other.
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
change between the moment when a deployment looks at it and the moment when it is recorded. `w13` fails only where the ledger
cannot be written, so that no record is possible. A refusal without a record while the ledger is well would break
`docs/THREAT_MODEL.md` ("the refusal is audited"). At `209ae9f` the documents have the general rule of `w6`, and do not name its
three cases that fail there: a clock that was ahead, a commit that git cannot read, and a binding that nobody can read.

## How a fault gets to its place

A scenario (`chronos-scenario/1`) names each fault by what it strikes: "command 6, just before its first `append`".
`points.c` is a small library that is loaded into the program before it starts (`LD_PRELOAD`). Each thread tells the harness
what it is about to ask of the system, and waits until it may go on: to open the configuration, the data or the ledger, to
start a program, to send or to answer, to lock the ledger. SQLite, which is a part of the program, reports the text of each
statement through its own tracing interface. So one thread of a command runs at a time, and each step takes one tick. No function
of IntelligenceOS is replaced. What a service does to take a second request while it works on the first is not put in order: two
logs can differ there in the order of two lines. What the commands come to, and the checks, are the same each time.

- A **pause** lets the other commands go on while this one stands still. A **kill** is a SIGKILL.
- While the ledger is **unwritable**, each write to its files fails with "no space left" (`ENOSPC`).
- While it is **unreadable**, each read of its files fails with an input/output error (`EIO`), and each write fails as well. This is
  harder than most failing disks: before each statement `points.c` also makes SQLite forget the pages that it has in memory. Without
  that, a gateway can go on from memory and never notice. `w12` fails at `209ae9f` only under this condition.
- The **clock** of the programs is the harness's. The gateway reads its evidence again after five seconds. Nothing waits for
  that: the clock says that five seconds have passed.

The stand-in and the workspace are made from the commands of a scenario alone. They never learn of a fault.

There is one exception in the driver. Whether a request is about to write its decision or its outcome cannot be seen from outside.
Only if a fault names one of the two, the driver asks the gateway itself (`POST /v1/route`, which records nothing). If the gateway's
evidence is due for a refresh at that tick, each of them waits for the other, and the run is inconclusive. The same is so while the
ledger cannot be read.

A fault before `route`, `read-deployments`, `read-waiver` or `read-training` is refused: a step there leaves no trace that a
second look could confirm. So is every field and every value that `scenario.py` does not know, every combination that the model
refuses, and a few more that the workspace cannot carry out as the model means them. Nothing is left out without a word.

Whether a promotion is better comes from the scenario (`better`). The program decides it by comparing two evaluations, so the
workspace ranks them all before the first command starts: the evaluations of the model that is promoted as the better one above all
others, and among the rest a later one above an earlier one. So two different models that are both called better are refused.

The ledger keeps whole seconds, and a second is ten ticks. So evidence can be too old here up to nine ticks before it is for the
model. In the scenarios here it makes no difference.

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
  last ones are printed, and not hidden. So are the places before a request's record where the driver says that it cannot put a fault.
- Single lines of right logs are changed: the time of a record, a lock that failed.

What this cannot see:

- Whether `points.c` tells the truth. Both opinions rest on it.
- A safeguard that depends on real parallel work. One thread runs at a time.
- A disk that loses what it had confirmed, a torn write, a loss of power, and a disk that is full for some writes and not for others.
- A gateway that is held just before it writes, while another request comes. Its ledger is behind one lock, so the second one waits,
  and the run is inconclusive.
- What goes on behind an answer that is held up. The harness stops the thread that would send it, and a request that waits for the
  control API has been woken on that same thread. So it starts only when the answer is out. A slow client does not do that. A request
  that comes later is not held up.
- A program that is slow. One that is quiet for about 30 ms while another one is held counts as waiting for it. If it was only slow,
  the run is inconclusive, and not wrong. This can happen where `git` is slow.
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

`w11` does not look at NeuralSurgeon's records. `intelos train` writes one of them before its own, so a training that is killed or fails
between the two leaves it there (`training-half-recorded`). `docs/` does not say whether it may.

For a gate, evidence is outdated in the sense of `w6` if it was so at every moment since the gate began: a gate takes the time before
it reads, and one that is held in between can pass on evidence that has become too old. For a deployment `w1` looks at the moment of the
record. Both look at the time of evidence only where the configuration sets `max_age`, as the program does and `THREAT_MODEL.md` says.
`ARCHITECTURE.md` and `INTEGRATION_SPEC.md` promise it for evidence from the future without that condition. Without `max_age` such
evidence passes, and no check fails for it. At `209ae9f` a rollback cannot be told which deployment it is to undo. Where a scenario says `names`, `w17` judges there
what the program then undoes.

`w13`, `w18` and, before the repairs, `w7`, `w8`, `w12`, `w16` and `w17` are questions: at that commit no document promises
them.

## Does it notice when a safeguard is gone?

`damaged.py` has 98 damaged copies of the source, most with one text replaced, and runs all scenarios with each of them. It writes
`damaged.csv`: what was damaged, and which scenarios and checks noticed. A copy is caught if a run differs from `known.json`.
In most copies a check fails. In the others only the end of a command or a count is different. These are safeguards whose loss breaks none of
the rules above in a scenario that is here.

Four copies cannot be told from the whole program, because something else gives the same protection. `damaged.py` names it
for each. Where it is one other text, there is also a copy without both, and that one is caught.

**No copy covers these safeguards**, and no scenario tries them:

- The ledger: the triggers that forbid to change or delete a record, a chain that is broken before the program starts, a ledger of
  a newer version, and a record with a time that is no time.
- The configuration: that an unknown field in it is an error, and policies with signatures and keys.
- Data: the pinned digest of a dataset (`dataset_sha256`), a dataset without items, a file of weights that an evaluation compares
  with the pin, training data that contains items of the evaluation, and an evaluation in which requests failed.
- A training run: that it is bound to its data; one without NeuralSurgeon's record; and one that NeuralSurgeon did not analyse, saw
  running or stopped, or wrote in a format or with a status that the program does not know. Also a waiver that matches nothing.
- Evidence of other tools: what `codeproof` is given for its check (the approved configuration, the key), a report without a verdict
  or a digest, an envelope of Chronos about an exploration or a minimization, and each single rule of its contract.
- Deployments: names of aliases that are not valid or are the name of a model, deployments without a task or for another task, a
  deployment whose model is not in the configuration any more, that a rollback goes to another model and not to the same one, and a
  promotion where nothing is deployed or the model in use has no evaluation.
- The control API: that a field or a body which it does not understand is refused.
- A request: what its record says beside the evaluation (model, `request_id`, class of data, location, tokens), and **that no record
  holds the content of a request**; that a record which was there already does not count as written; classes of data and where a
  model runs; a policy that demands a task for every request; a task, class or model that is unknown; and that a client's own
  credentials are not passed on.
- Services: tokens and who may use the API, health pages, answers that are streamed, limits on time and size, a model server that
  fails or does not answer, and two gateways at once.
- The commands `mesh`, `sandbox`, `agent`, `record` and `mcp`.

## Scenarios

They are in the format of Chronos (`chronos-scenario/1`), and its model of this program reads the same files. `ways.json` adds what the
model does not know: where a result can come about in more than one way, which one it is. An evaluation, for instance, is
inconclusive because its answers are mixed, or because there are too few. The model is told only that it is inconclusive. The entry
names the digest of its scenario, so it cannot be used for another one.

One scenario goes further. In `policy-edited-elsewhere` the model sees a list with one more model, and here the providers, the tasks,
the policy and the gateway change instead. For both this is a configuration that nobody approved. `scenario.py` takes this only if nothing
uses that model.

Simulations are made from two examples of their contract, which `build.sh` takes from the pinned commit. Their names, their
digests, and for an inconclusive one the state of the checkout that they were built from, are changed to fit the scenario.

`damaged.py` needs about 1 GB of space.

## Source

Written by an AI agent for the owner of this repository. Another AI agent, which wrote neither this harness, nor the model, nor the program,
looked at it twice. 29 scenarios are copies from Chronos, with the digests that its predictions name. Another 39 came with this
harness, because the 29 left safeguards untouched; 23 of them were added after the two looks. Their predictions were made by the same
model, without a change to it, before they ran here.

Another 8 came later. A third look, at Chronos's predictions for a campaign, ran about 1,500 other scenarios with this harness and
found mistakes in the harness and in the model. In the harness these were corrected:

- A promotion followed the order of the evaluations, and not what the scenario says about `better`.
- A ledger that became unreadable while the program was held was still answered from the pages that SQLite had in memory.
- `checks.py` took a refused request for `auto` for a failure, and a write that failed for a reading that failed.
- It did not name the two messages with which a command refuses because it cannot read the ledger.

The 68 older scenarios end as before. The 8 are made from scenarios that showed the mistakes, so they had run before their
predictions were made, and those come from a corrected model (`+m3`). They keep the corrections in place, and are no evidence of
their own.

The last 3 came after Chronos's campaign of 12,040 runs, from an agent that reviewed it and from the author's answer to it. They had run
before their predictions were made, and those come from a corrected model (`+m4`). `api-answer-held` keeps the mistake of the model that
the campaign found: the control API can take the next request before the last answer is out. `api-older-answer-held` keeps a mistake of
this harness: it held a request for every answer that was not out yet, and not only for the one right before it. No run of the campaign was
different because of that.
