# `chronos.simulation-evidence/1`

The evidence envelope that `chronos envelope` writes for a Chronos evidence
bundle. It is an [evidence envelope v1](../../../../schemas/evidence-envelope.v1.schema.json)
with `source: "chronos"` and a `detail` that this contract defines.

| | |
|---|---|
| **Owner** | Chronos (`Marioiubas/chronos`). Chronos decides what these fields mean (Chronos ADR-0050, and ADR-0051 for this shared copy). |
| **Producer** | `chronos envelope MANIFEST\|DIR OUT [bind=REPO]`. Chronos never ingests, seals or signs. |
| **Consumer** | IntelligenceOS `src/contracts.rs`, which places records that satisfy this contract in the **simulation** posture group. |
| **Schema** | [`envelope.schema.json`](envelope.schema.json), pinned by SHA-256 in [`../../../MANIFEST.json`](../../../MANIFEST.json) and in `src/contracts.rs`. |
| **Fixtures** | `fixtures/valid/`: real envelopes Chronos wrote at a clean revision. `fixtures/invalid/`: each breaks one rule, with the expected outcome in the manifest. |

## What a record says

Every record is a **simulated result**: a seeded run of a model in logical
time, not an observation of a deployed system. It is evidence about the model
and the scenario, never about a running service. The title always ends in
"simulated, not observed", and `detail.time` says that a tick is not a measured
second.

| `kind` | From | `status` |
|---|---|---|
| `simulation_run` | `chronos scenario` | `pass`, `fail` or `inconclusive` (below) |
| `simulation_exploration` | `chronos explore` | always `info` |
| `simulation_minimization` | `chronos minimize` | always `info` |

`subject` is `simulation:MODEL/NAME`, for example
`simulation:raft/power-later-torn`. `detail.bundle` names the bundle manifest
and its three SHA-256 digests, which `chronos verify-evidence` recomputes;
`detail.build` is the Chronos build (revision, `tree`, source digest, Rust
release).

### Status of a run

Chronos computes it this way, and the consumer refuses any other combination:

- **fail** exactly when at least one invariant failed
  (`detail.invariants.failed ≥ 1`);
- **pass** only when no invariant failed, at least one was exercised
  (`passed ≥ 1`), and the build is rebuildable: `build.tree` is `clean` and
  `build.revision` is a 40-hex commit;
- **inconclusive** otherwise (no invariant exercised, or an unclean build).

Hypotheses (`hypotheses_failed`) are reported and never change the status.

## Rules the consumer enforces

A record is simulation evidence only if all of these hold. A record that claims
the contract (its source is `chronos`, its `detail.spec` names a Chronos
contract, or its subject starts with `simulation:`) and breaks any of them is
kept in the **operational** group with a `contract_error`, where it can make
the operational verdict fail or inconclusive but never pass.

1. `source` is `chronos`. No other source may use this contract.
2. `subject` is `simulation:MODEL/NAME` (identifiers of letters, digits, `_`, `-`, `.`).
3. `kind` is one of the three above, from the matching bundle command.
4. `detail.spec` is `chronos.simulation-evidence/1`; an unknown version is not trusted.
5. `detail.evidence_class` is `simulated result`.
6. `detail.bundle` digests are 64 lowercase hex characters, and `manifest` is a
   flat `*-evidence.json` file name.
7. `detail.build`, `detail.model`, `detail.time` and a non-empty
   `detail.limitations` are present.
8. A run has its invariant counts, its `failing` list, and SHA-256 digests for
   its scenario file and trace, and its status follows the rules above.
9. Exploration and minimization records carry their own fields and are `info`.

Unknown top-level fields are refused at ingest by the base envelope
(`deny_unknown_fields`), before this contract is consulted.

## What this contract does not do

- It does not make a simulation an operational result. A passing run never
  counts toward the operational verdict, and a failing run never makes it fail.
  A release that should depend on simulations requires them explicitly, for
  example `intelos gate -r chronos` or `-r chronos/simulation:raft/power-later-torn`.
- It does not seal the bundle. Anyone who can write the bundle's files can
  recompute its digests; `detail.binds` (optional) makes the record stale when
  the bound repository or files change.
- It carries no reviewer, signature or sign-off.

## Changing it

A change starts in Chronos (an ADR there), and lands here as a new or updated
directory, a new schema digest in `MANIFEST.json`, the same digest in
`src/contracts.rs`, regenerated fixtures, and consumer tests. A change that
alters what an existing field means, or which status a record may carry, is a
new version (`/2`); the consumer keeps refusing versions it does not know. See
[`contracts/README.md`](../../../README.md).
