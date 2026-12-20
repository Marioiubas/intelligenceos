# Posture groups: operational and simulation evidence

Status: **proposed** in a draft pull request; not merged, not deployed.

## The problem

Posture used to have one verdict over every subject in the ledger. Chronos
writes evidence about *simulations*: seeded runs of a model in logical time.
Some of those runs fail on purpose, because they are designed counterexamples.
In Chronos's experiment EXP-0047, one such run made the whole workspace `FAIL`,
although nothing about a real system had failed. The reverse was also possible:
a ledger with only passing simulations had a `PASS` posture, although no real
system had been checked.

## The rule

Every posture entry belongs to one group.

| Group | What is in it | Its verdict decides |
|---|---|---|
| `operational` | Evidence about the real system: everything that is not simulation evidence | `verdict`, and `intelos gate` without requirements |
| `simulation` | Records that satisfy a registered simulation contract (today `chronos.simulation-evidence/1`) | Only `groups.simulation.verdict`, and gates that require it explicitly |

- **Classification comes from the contract, not from a label.** `src/contracts.rs`
  places a record in `simulation` only when it satisfies every rule of
  [`contracts/chronos/simulation-evidence/1`](../contracts/chronos/simulation-evidence/1/README.md):
  the owning source (`chronos`), the kinds, `detail.spec`, the structure, and
  the status rules (fail exactly when an invariant failed; pass only from a
  clean build with no failed and at least one exercised invariant). There is
  no setting, flag or field a producer or an operator can use to set evidence
  aside.
- **Fail closed.** A record that claims the contract (source `chronos`, a
  Chronos `detail.spec`, or a `simulation:` subject) and breaks a rule stays
  `operational`, with `contract_error` explaining why. It can make the
  operational verdict fail or inconclusive, never pass. A failure cannot be
  hidden by labelling it a simulation, and a malformed simulation cannot pass.
- **Simulation failures stay visible.** They keep their recorded status and
  effective status, count in `groups.simulation`, are listed under
  "Simulation" by `intelos status`, and fail `intelos gate -r chronos`.
- **Simulations never establish operational correctness.** A passing
  simulation is not counted in the operational verdict. A ledger whose only
  evidence is simulations has operational verdict `inconclusive`.
- **An empty group is inconclusive,** never pass. This includes a group whose
  only records are `info` (they never enter posture).
- **Explicit requirements are unchanged.** `-r SOURCE` and `-r SOURCE/SUBJECT`
  match entries in any group. `intelos gate -r chronos` and
  `-r chronos/simulation:raft/power-later-torn` behave as before. A release
  that should depend on simulation regressions requires them explicitly, in
  CI or in `[gate] require`. Which requirements a release must meet is decided
  outside this repository (Noetform Assurance); this change does not alter any
  acceptance pin.
- **Nothing in the ledger changes.** Records, hashes, statuses, staleness and
  payload digests are exactly as before; groups are computed when posture is
  read.

## `status --source`

`intelos status --source NAME` (and `GET /api/v1/status?source=NAME`, and the
MCP `posture` tool's `source`) shows only that source's entries. It is a
display filter: `verdict` and `groups` still cover the whole ledger, the output
says how many subjects are shown of how many, and `intelos gate` has no such
option. It cannot be used to weaken a gate.

## Output

`intelos status --format json` (and `GET /api/v1/status`):

```json
{
  "verdict": "pass",
  "verdict_scope": "operational",
  "groups": {
    "operational": {"verdict": "pass", "subjects": 1, "pass": 1, "fail": 0, "inconclusive": 0, "contract_errors": 0},
    "simulation":  {"verdict": "fail", "subjects": 6, "pass": 5, "fail": 1, "inconclusive": 0, "contract_errors": 0}
  },
  "generated_at": "…",
  "entries": [
    {"seq": 4, "source": "chronos", "subject": "simulation:raft/power-later-torn", "kind": "simulation_run",
     "status": "fail", "effective": "fail", "stale": null, "recorded_at": "…", "title": "…",
     "group": "simulation", "contract": "chronos.simulation-evidence/1"}
  ],
  "shown": {"source": "chronos", "entries": 6, "of": 7}
}
```

`shown` is present only with a source filter; `contract` and `contract_error`
only when they apply.

## Compatibility

| Consumer | Effect |
|---|---|
| Workspaces without Chronos evidence | No change in any verdict or exit code. Every entry is `operational`. |
| Workspaces with Chronos evidence | `verdict` and the requirement-less `gate` no longer include it: a failing simulation no longer fails them (exit 1 → 0 or 3), and passing simulations alone no longer pass them (exit 0 → 3). `gate -r chronos…` is unchanged. |
| A record that claims the Chronos contract and breaks it | Never counts as a pass anywhere, including `gate -r chronos` (exit 0 → 3). Chronos's own envelopes satisfy the contract (tested against its fixtures). |
| `status --format json` / `GET /api/v1/status` readers | Additive fields: `verdict_scope`, `groups`, `shown`, and per entry `group`, `contract`, `contract_error`. Existing fields keep their names and types; `verdict` now means the operational verdict, which `verdict_scope: "operational"` makes explicit. A reader that wants the old all-evidence verdict combines both groups itself. |
| `intelos status` text | The first line now counts operational subjects ("… operational)"); a second line gives the simulation verdict when there is simulation evidence, and simulation entries are listed under their own heading. |
| `intelos status --format markdown` | Adds a Group column and a simulation summary line. |
| MCP `posture` / `gate` | Same JSON as the CLI; `posture` takes an optional `source` (display only). |
| Studio | Parses both shapes: `groups` and `verdict_scope` are optional, and an entry without `group` is operational. The Overview headline is "Operational posture" when `verdict_scope` is present ("Workspace posture" otherwise), with Chronos simulations in their own row. |
| Ledger files, hashes, `intelos verify` | Unchanged. No migration. |
| `[gate] require` in `intelos.toml` | Unchanged. An empty list now means the operational verdict. |

## Out of scope

- Other research sources. A new group member needs its own contract under
  `contracts/`, its own rules in `src/contracts.rs`, fixtures and tests.
- Reliability Studio views and an artifact store for Chronos bundles: their
  own reviewed milestone.
- Any acceptance decision: tests passing here are implementation tests, not
  release acceptance.
