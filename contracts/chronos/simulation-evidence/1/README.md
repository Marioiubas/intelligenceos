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
| **Fixtures** | `fixtures/valid/`: real envelopes Chronos wrote at a clean revision. `fixtures/invalid/`: each breaks one rule, derived by hand from a valid fixture, with the expected outcome and the rule (schema or consistency) in the manifest. |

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

A record is simulation evidence only if it satisfies **the whole schema** and
**every consistency rule** below. A record that claims the contract (its source
is `chronos`, its `detail.spec` names a Chronos contract, or its subject starts
with `simulation:`) and breaks any rule is kept in the **operational** group
with a `contract_error`. There it counts as fail if its recorded status is
fail, and as inconclusive otherwise: it can never count as a pass, and a
failure cannot be hidden by a malformed claim.

### The schema

[`envelope.schema.json`](envelope.schema.json) is the canonical statement, and
`src/contracts.rs` checks it keyword by keyword. In summary:

1. `source` is `chronos`. No other source may use this contract.
2. `subject` is `simulation:MODEL/NAME` (identifiers of letters, digits, `_`, `-`, `.`).
3. `kind` is one of the three above, from the matching `bundle.command`.
4. `title` begins `Chronos PASS · `, `FAIL`, `INCONCLUSIVE` or `INFO` as the
   status says, and ends ` · simulated, not observed`.
5. `detail.spec` is `chronos.simulation-evidence/1`; an unknown version is not trusted.
6. `detail.evidence_class` is `simulated result`; `follows` is text and `binds` an object when present.
7. `detail.bundle`: `command`; `manifest`, a flat `*-evidence.json` file name;
   three 64-hex digests; and `verify`, `chronos verify-evidence MANIFEST`.
8. `detail.build` has `revision`, `tree`, `sources` and `rust` as text; `detail.time`
   is non-empty text; `detail.model` is an identifier; `detail.limitations` is a
   non-empty list of non-empty text.
9. A run has `scenario` (`name`, `file`, a digest, an integer `seed`),
   `threshold`, `invariants` (`verdict` `pass` or `fail`, four counts, and a
   `failing` list of `{id, kind: invariant|hypothesis, violations ≥ 1, first}`),
   `trace` (`file`, a digest, an `events` count) and a `replay` command.
10. A run's status follows the rules above in both directions: `failed ≥ 1` ⇔
    `fail` ⇔ `verdict: fail`; `pass` exactly when nothing failed, an invariant
    held, and the build is clean at a 40-hex revision; `inconclusive` otherwise.
11. Exploration (`space`, `explored`, `cells`, `kept`) and minimization (`from`,
    `to`, `target`, `seed`, `candidates`, `kept`) records are `info`.

Unknown top-level fields are refused at ingest by the base envelope
(`deny_unknown_fields`), before this contract is consulted. Fields inside
`detail` that the schema does not name are allowed (for example
`scenario.model_source`, `budget_spent`).

### Consistency

Cross-field rules JSON Schema cannot state. Chronos's `envelope` command
always satisfies them; the consumer's messages for them begin `inconsistent:`.

- C1. `detail.model` is the subject's `MODEL`.
- C2. `detail.bundle.manifest` is `NAME-COMMAND-evidence.json`, the subject's
  bundle, and `verify` names that manifest.
- C3. The title names the record: `Chronos STATUS · simulation|exploration|minimization of MODEL · NAME · …`.
- C4. A run's `scenario.name` is the subject's `NAME`, and its title states `seed N`.
- C5. A run's `failing` list holds exactly `failed` invariants and
  `hypotheses_failed` hypotheses, each check at most once.

### How parity is checked

`tests/contract_differential.rs` mutates every valid fixture systematically
(every field removed; every value replaced by other types and nearby invalid
values; an unknown field in every object; every combination of kind, status,
counts, verdict and build tree, with the title as is and rewritten) and checks
each mutant with an independent JSON Schema 2020-12 validator (the `jsonschema`
crate) and with the consumer. The consumer must never accept what the schema
rejects, and may reject what the schema accepts only by a consistency rule. A
rejected claim must never count as a pass. Each invalid fixture names, in
`MANIFEST.json`, whether the schema or a consistency rule rejects it, and a
test checks that too.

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
