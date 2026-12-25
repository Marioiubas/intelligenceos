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
  the whole schema (`envelope.schema.json`), the run status rules (fail
  exactly when an invariant failed; pass exactly when nothing failed, an
  invariant held and the build is clean at a known revision), the title rules,
  and the cross-field consistency rules (model, scenario and bundle identity
  agree with the subject; the `failing` list agrees with the counts). There is
  no setting, flag or field a producer or an operator can use to set evidence
  aside. A differential test checks the consumer against the canonical schema
  with an independent validator (see the contract README, "How parity is
  checked").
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

## Three statuses per entry

| Field | Meaning | Used for |
|---|---|---|
| `status` | As recorded in the ledger | Display, audit |
| `effective` | After staleness (`max_age`, `binds`): stale evidence is `inconclusive` | Display ("stale") |
| `counted_status` | `effective`, except that a contract error turns a pass (or info) into `inconclusive`; a fail stays a fail | Group verdicts **and counts**, the requirement-less gate, `-r` requirements, gate reasons, routing and deploy evaluation gates, and every Studio indicator that summarises or colours a verdict |

All three are kept; nothing is rewritten in the ledger. Before this change the
group counts and some Studio indicators used `effective`, so a malformed
"pass" could be counted as passing while the verdict said inconclusive.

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
     "status": "fail", "effective": "fail", "counted_status": "fail", "stale": null, "recorded_at": "…", "title": "…",
     "group": "simulation", "contract": "chronos.simulation-evidence/1"}
  ],
  "shown": {"source": "chronos", "entries": 6, "of": 7}
}
```

`shown` is present only with a source filter; `contract` and `contract_error`
only when they apply.

## Behavioural change: the default gate

This is a change in what a gate decides, not only additional JSON. A gate
with no requirements (`intelos gate` without `-r`, with `[gate] require = []`,
which is what `intelos init` writes; or the MCP `gate` tool without `require`
in such a workspace) used to combine every non-`info` entry. It now combines
**operational** entries only:

| Ledger | Before | After |
|---|---|---|
| No Chronos evidence | unchanged | unchanged |
| Operational pass + failing simulation | 1 (fail) | 0 (pass) |
| Operational fail + passing simulations | 1 | 1 |
| Only passing simulations | 0 (pass) | 3 (inconclusive) |
| Only simulations, one failing (EXP-0047) | 1 | 3 |
| A malformed Chronos "pass" | 0 | 3 |

Who relies on the requirement-less gate, as found in this repository:

- **Workspaces created by `intelos init`** whose CI runs `intelos gate` with no
  `-r`: the generated `intelos.toml` has `require = []`. If such a workspace
  also ingests Chronos envelopes, its default gate changes as above. To keep
  gating on simulations, add `"chronos"` (or specific subjects) to
  `[gate] require` or pass `-r chronos`.
- **MCP clients** calling `gate` with no `require` in such a workspace.
- **Not affected:** the CI example in `README.md`, the Studio's Developer page
  and the site's Platform page all use `intelos gate -r codeproof`;
  `examples/order-extraction` has no `[gate]` section and no simulation
  evidence; no workflow in `.github/` runs `intelos gate`; the control API has
  no gate endpoint; deployment and routing gates read model evaluations (now
  by `counted_status`, which is identical for records without a contract
  claim).

Workspaces outside this repository (other Noetform repositories, release
pipelines) were not inspected; their owners should check for a bare
`intelos gate` before this is merged. Release acceptance is controlled
separately (Noetform Assurance) and may require simulation regressions
explicitly; this change does not alter any acceptance pin.

## Trust: unsigned simulation evidence

Simulation records are accepted under the same trusted-ingest assumption as
every other envelope: whoever can run `intelos ingest` (or write the ledger)
is trusted to name the source. Source names are self-asserted, Chronos
bundles are unsealed, and the contract checks consistency, not authenticity.
The contract therefore only ever *removes* evidence from the operational
verdict when it is well-formed simulation evidence, and a malformed claim is
never counted as a pass. It cannot be used to add a pass. Authenticating
producers (signed envelopes, or sealed bundles) is future work to be designed
together with CodeProof and AegisQ, so that all three producers use one
scheme; nothing here implements or assumes it.

## Compatibility

| Consumer | Effect |
|---|---|
| Workspaces without Chronos evidence | No change in any verdict or exit code. Every entry is `operational`. |
| Workspaces with Chronos evidence | **Behavioural change** (above): `verdict` and the requirement-less `gate` no longer include it: a failing simulation no longer fails them (exit 1 → 0 or 3), and passing simulations alone no longer pass them (exit 0 → 3). `gate -r chronos…` is unchanged. |
| A record that claims the Chronos contract and breaks it | Never counts as a pass anywhere, including `gate -r chronos` (exit 0 → 3). Chronos's own envelopes satisfy the contract (tested against its fixtures). |
| `status --format json` / `GET /api/v1/status` readers | Additive fields: `verdict_scope`, `groups`, `shown`, and per entry `counted_status`, `group`, `contract`, `contract_error`. A reader that summarised entries by `effective` should use `counted_status`; they differ only for entries with a contract error. Existing fields keep their names and types; `verdict` now means the operational verdict, which `verdict_scope: "operational"` makes explicit. A reader that wants the old all-evidence verdict combines both groups itself. |
| `intelos status` text | The first line now counts operational subjects ("… operational)"); a second line gives the simulation verdict when there is simulation evidence, and simulation entries are listed under their own heading. |
| `intelos status --format markdown` | Adds a Group column and a simulation summary line. |
| MCP `posture` / `gate` | Same JSON as the CLI; `posture` takes an optional `source` (display only). |
| Studio | Parses both shapes: `groups`, `verdict_scope` and `counted_status` are optional, an entry without `group` is operational, and without `counted_status` the Studio derives it the same way (`countedStatus` in `schemas.ts`). The dial, the counts, the bar, the evidence chips and the attention list use the counted status. The Overview headline is "Operational posture" when `verdict_scope` is present ("Workspace posture" otherwise), with Chronos simulations in their own row. |
| Ledger files, hashes, `intelos verify` | Unchanged. No migration. |
| `[gate] require` in `intelos.toml` | Unchanged. An empty list now means the operational verdict. |

## Out of scope

- Other research sources. A new group member needs its own contract under
  `contracts/`, its own rules in `src/contracts.rs`, fixtures and tests.
- Reliability Studio views and an artifact store for Chronos bundles: their
  own reviewed milestone.
- Any acceptance decision: tests passing here are implementation tests, not
  release acceptance.
