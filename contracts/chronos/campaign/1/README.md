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
  evidence, and `chronos envelope` refuses it. How IntelligenceOS should place
  such a report is open. This contract does not decide it, and the report's
  own format is not proposed here.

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
