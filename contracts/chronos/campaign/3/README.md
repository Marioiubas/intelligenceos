# `chronos.campaign/3` (draft, no consumer yet)

[Version 2](../2/README.md) with one more field, `not_seen`: **the file says before
the runs what its harness cannot see. Anything else that a prediction names and a
run does not show is a gap.** In the file itself the format is named
`chronos-campaign/3`.

| | |
|---|---|
| **Status** | **Draft. Nothing in IntelligenceOS reads this format**, and it changes no posture, gate or verdict. Like versions 1 and 2, it should be merged only when there is a consumer. |
| **Owner** | Chronos (`Marioiubas/chronos`), ADR-0074. |
| **Read by** | `chronos campaign FILE OBSERVATIONS DIR`, which still reads versions 1 and 2 too. |
| **Schema** | [`campaign.schema.json`](campaign.schema.json), pinned in [`../../../MANIFEST.json`](../../../MANIFEST.json). |

## Why it exists

In version 2 a predicted measurement or exit code that a run does not have leaves no
trace, and a check that is `not_observable` is only counted. So a campaign could
agree although nobody had looked. Chronos read its 15 recorded campaigns again
(EXP-0124): nine had passed something over, and the records did not name all of it.

Not every silence is a mistake. A harness outside a program cannot see what happens
inside it. This version has a place to say so.

## The field

`not_seen` is a list, and it may be empty. It may not be left out. Each item has
exactly these fields:

| Field | Meaning |
|---|---|
| `what` | A check or a measurement by its name in the predictions, or `exit-code`. |
| `platforms` | `"all"`, or a list of names from `platforms`. |
| `scenarios` | `"all"`, or a list of names from `scenarios`. `"all"` means each scenario that can have it. |
| `why` | The reason, as a text. A reviewer has to judge it; no program can. |

## Rules

The rules C1 to C6 of version 1 and those of version 2 hold here. The schema cannot
express these:

- C7. Every name in `platforms` and `scenarios` is one of this campaign's.
- C8. **An item fits something.** In a scenario that is named, the prediction has the
  thing. With `"all"`, at least one has it. An outcome or a fault fits nothing. This
  way a typing error excuses nothing.
- C9. No two items cover the same thing in the same scenario on the same platform.

## What is a gap

The run is compared all the same, and the gap has version 2's kind, `silent`.

| What a run does not show | Gap? |
|---|---|
| A check that the prediction names, also one that no run of the model judged | Yes, unless `not_seen` covers it |
| A measurement that the prediction names | Yes, unless `not_seen` covers it |
| The exit code of a job that ended, by the run's own outcome | Yes, unless `not_seen` covers it |
| An outcome, or a fault that the scenario has | Always |
| Something to judge (`not_exercised`), where every run of the model judged the check | Always |
| Something to judge, where only some runs of the model did | No, it can be true. The command names it |
| A time in ticks, which no observation may hold, or `wait_exit_code`, which is `exit-code` under another name | No |

`not_observable` is now a gap too, unless `not_seen` covers it. In version 2 it is none.

If a run shows a thing that `not_seen` covers, it is compared as always.

## The report

`chronos campaign` writes `chronos-campaign-report/2` for this version. It is
`chronos-campaign-report/1` and the list `not_seen`. Each item of the list repeats the
campaign file's and adds three numbers:

| Field | Meaning |
|---|---|
| `runs_compared` | the compared runs on its platforms, in the scenarios that can have it |
| `runs_without_it` | how many of them did not show it |
| `predicted_failures_not_seen` | how many of those had a check that the model failed at least once |

For a first reader, version 1's README holds with these changes:

- R1. The report's `schema` is `chronos-campaign-report/2`.
- R4. Each item of the report's `not_seen` has the four fields of the campaign file's
  item, in the same order of items.
- R6. A gap can also be `silent`. Like an `extra` one, it is not part of the sum.
- **Show the list next to the result, with its reasons and numbers.** "Agrees" here
  means: agrees in everything but this.

## What it does not do

- **It does not check a reason.** A false one passes.
- **It does not show that the list was written before the runs.** `written` is a
  statement, as in version 1.

## Fixtures

- **No campaign of this version has been run yet.** So the valid fixture is not a real
  one, which is an exception to the fifth rule in
  [`contracts/README.md`](../../../README.md). The first real file should replace it.
- `fixtures/valid/computemesh-1.3.0-services.json` is version 1's real file with
  `schema` changed and `not_seen` added. That list was made afterwards, and `written`
  says so. Chronos compared the recorded 460 runs with it: 40 gaps are left, which
  the file may not excuse.
- `fixtures/invalid/` is that file with one rule broken each. Chronos refuses each of them.
  The invalid files of versions 1 and 2 are not repeated, except one: a test shows that
  the schemas differ in nothing but what is said here.

## Changing it

As in [`contracts/README.md`](../../../README.md): it starts with an ADR in
Chronos. A changed meaning is a new version.
