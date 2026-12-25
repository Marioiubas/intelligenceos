# `chronos.campaign/1` (draft, no consumer yet)

A file that states what a campaign of real runs must contain: which program was
tested, with which predictions, and how many runs there must be. A comparison
can then notice a run that is missing. In the file itself the format is named
`chronos-campaign/1`.

| | |
|---|---|
| **Status** | **Draft. Nothing in IntelligenceOS reads this format**, and it changes no posture, gate or verdict. It should be merged only when there is a consumer. |
| **Owner** | Chronos (`Marioiubas/chronos`), ADR-0066 P6. |
| **Written by** | the people or agents who plan a campaign, by hand. |
| **Read by** | `chronos campaign FILE OBSERVATIONS DIR`. |
| **Schema** | [`campaign.schema.json`](campaign.schema.json), pinned in [`../../../MANIFEST.json`](../../../MANIFEST.json). |
| **Fixtures** | `fixtures/valid/`: the one campaign written so far, byte for byte as in Chronos at `2a41a7d`. `fixtures/invalid/`: that file with one rule broken each. |

## Why it exists

Each prediction can already be compared with its runs. Nothing said how many
runs there should have been, so a run that was lost or left out went unnoticed.

## What the fields mean

| Field | Meaning |
|---|---|
| `accepts` | Always `nothing`. A campaign accepts no release. |
| `pins` | Always `research`. The digests say what was tested, not what may be released. They are not Alpha 001 pins. |
| `evidence_class` | `implementation test (SYSTEM, local host)`: real runs of a program on test machines, not production observations. |
| `written` | `before any run` or `afterwards`, and a note. This is a statement. The repository's history is what can confirm it. |
| `target` | The system, its repository and version, and the 40-digit revision. |
| `harness` | What ran it: repository, name and revision. |
| `platforms` | For each one, the directory of its observations and the SHA-256 of the binary and the archive. |
| `runs_per_scenario` | How many runs each scenario must have on each platform. |
| `scenarios` | Each scenario and its prediction, by file and SHA-256. Paths are relative to the campaign file. |
| `evidence` | How many days the evidence is kept (at least 30), and where. |
| `review` | Who must review, and what. There is no field for a review that was done. |
| `limitations` | What the campaign does not cover. |

## Rules

The [schema](campaign.schema.json) is the canonical statement of the fields.
Unknown fields are refused everywhere. Some rules cannot be written in JSON
Schema:

- C1. Two platforms do not share a name, and neither's directory lies in the other's.
- C2. A scenario is named once.
- C3. Every file named with a SHA-256 exists and has it.
- C4. Each prediction has the scenario's name, was made from that scenario file,
  and is about `target.system` at `target.revision`.
- C5. `target.system` is a system Chronos has a model of, and `evidence_class` names it.
- C6. No field is given twice, and numbers are written as integers.

## What the command says

Its statuses are `agrees`, `differs` and `incomplete`. A run that is missing,
extra or inconclusive, or that came from another binary, revision, harness or
scenario, makes the campaign `incomplete`, even if every other run agrees.

- **`agrees` is not acceptance.** It includes failures that were predicted and then observed.
- **Chronos never sees the binary.** Its digest is what the harness wrote.
- **A campaign gets no evidence envelope.** Its report is not simulation
  evidence, and `chronos envelope` refuses it.

## What the first reader must do

**Proposed. Nothing implements it yet**, and the owner of IntelligenceOS decides
it. The rule behind all of it: **a campaign result is never a pass**, and an
incomplete one is never shown as anything but incomplete.

### Its input

`chronos campaign FILE OBSERVATIONS DIR` writes three files into `DIR`. The
reader takes the first two and the campaign file itself:

| File | Format | Used for |
|---|---|---|
| `NAME-campaign.json` | `chronos-campaign-report/1` | the result |
| `NAME-campaign-evidence.json` | `chronos-evidence/1` | the report's SHA-256 |
| the campaign file | `chronos-campaign/1`, this contract | what there should have been |
| `NAME-verdicts.csv` | one row per verdict | not needed |

### What to do with each result

The report's `status` has three values. "Complete" is not one of them: it means
that `gaps` is empty. "Inconclusive" describes a single run and makes the whole
campaign `incomplete`.

| Result | In the report | Show | Record | Exit code |
|---|---|---|---|---|
| Complete, as predicted | `status: "agrees"`, `gaps: []`, `discrepancies: 0` | "complete, agrees with its predictions", and the number in `verdicts.reproduced` as predicted failures that were observed | `info` | 0 |
| Complete, not as predicted | `status: "differs"`, `gaps: []`, `discrepancies` ≥ 1 | "complete, N discrepancies", and each `notable` item whose `verdict` is `discrepancy`, as open questions | `info` | 1 |
| Incomplete | `status: "incomplete"`, `gaps` not empty | "incomplete, `runs_compared` of `runs_expected` runs", every gap with its `kind`, `file` and `why`, and the discrepancies if there are any | `info` | 3 |
| Incomplete because of inconclusive runs | the same, with a gap of `kind: "inconclusive"` | the same, and how many gaps are of that kind | `info` | 3 |
| Not trusted | a rule below is broken | the rule and the values | nothing | not 0 |

- **A discrepancy is not yet a fault of the program.** The model, the harness or
  the prediction can be wrong too. Someone has to find out which.
- **Agreement is not health.** A campaign agrees when a failure was predicted and
  then seen. In the real one here, 60 verdicts are such failures.
- **Runs that were compared do not make up for a gap.** Never show "459 of 460
  agree" without "incomplete".

### Which fields to trust

Refuse the input unless all of these hold:

- R1. In the report, `schema` is `chronos-campaign-report/1`, `accepts` is
  `nothing` and `evidence_class` is `comparison of a simulated result with an
  implementation test`.
- R2. In the manifest, `schema` is `chronos-evidence/1`, `command` is `campaign`,
  `experiment` is the report's `name`, and exactly one item of `files` has the
  `path` `NAME-campaign.json`, with the report's SHA-256.
- R3. The campaign file has the SHA-256 in the report's `campaign.sha256` and
  satisfies [`campaign.schema.json`](campaign.schema.json).
- R4. The report repeats the campaign file:

  | Report | Campaign file |
  |---|---|
  | `name`, `written` | `name`, `written` |
  | `system`, `system_revision` | `target.system`, `target.revision` |
  | `harness`, `harness_revision` | `harness.name`, `harness.revision` |
  | `review_required` | `review` |
  | `platforms[].platform`, `.binary_sha256`, `.archive_sha256` | `platforms[].name`, `.binary_sha256`, `.archive_sha256`, in the same order |
  | `platforms[].scenarios[].scenario` | `scenarios[].name`, in the same order |

- R5. `runs_expected` is the number of `platforms`, times the number of
  `scenarios`, times `runs_per_scenario`, all from the campaign file.
- R6. Each gap's `kind` is `missing`, `inconclusive`, `refused` or `extra`.
  `runs_compared` plus the gaps of the first three kinds is `runs_expected`, and
  `runs_compared` is the sum over `platforms` and over their `scenarios`. An
  `extra` run is not one of the expected ones, but it is a gap.
- R7. `discrepancies` equals `verdicts.discrepancy`, its sum over `platforms`, and
  the number of `observations` in the `notable` items whose `verdict` is
  `discrepancy`.
- R8. `status` is `incomplete` if `gaps` is not empty, else `differs` if
  `discrepancies` is not 0, else `agrees`. The manifest says the same in
  `results.invariants.status` and in the `status` of its one artifact of `kind`
  `campaign-report`.

**Do not read completeness from anywhere else.** For an incomplete campaign:

- the manifest's `results.runs` still says that every run completed (`expected`
  459, `completed` 459), because it counts the runs that were compared;
- `chronos verify-evidence` still succeeds, because it checks files, not results.

R1 to R8 find an inconsistent or edited report. They do not show who wrote it:
nothing is signed.

### Where the result goes

- **Record every result as `info`,** with `source` `chronos`, `subject`
  `campaign:SYSTEM/NAME` and `kind` `campaign_report`. It then enters no posture
  group, no count and no gate. `-r chronos/campaign:SYSTEM/NAME` finds no
  evidence, which is inconclusive.
- **Show it in a view of its own** that takes the newest record of each subject.
  `Ledger::latest` cannot serve it, because it leaves out `info` records.
- **Never place it in the simulation group.** It compares a simulation with real
  runs. `contracts::classify` has to know the new kind. Today it would report a
  contract error for any record of `chronos` that is not simulation evidence.
- **Always show these with it:** that the runs were made on test machines and are
  not observations of production; `system_revision`; that it accepts nothing;
  `review_required` as reviews still owed, because no field says that one was
  done; and, when `written.when` is `afterwards`, that the file fixed nothing
  before the runs.

A campaign that should count in a gate would be a new decision and a new version.

## Differences from the other contracts here

- **No consumer.** The other contract is enforced by `src/contracts.rs`. This one is
  only described. `tests/contract_campaign.rs` checks the fixtures against the
  schema, not a consumer.
- **The valid fixture is hand-written**, because a person writes such a file. It is
  a real one, used for EXP-0069 in Chronos. It was written **after** those runs and says so.
- **Its paths are Chronos's.** The files it names are not copied here, so C3 and C4
  can only be checked in Chronos.

## Changing it

As in [`contracts/README.md`](../../../README.md): it starts with an ADR in
Chronos. A changed meaning is a new version.
