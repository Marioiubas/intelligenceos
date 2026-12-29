# `chronos.campaign/2` (draft, no consumer yet)

[Version 1](../1/README.md) with two differences. **A commit's name may have 40 or
64 hex digits,** and **a check that has gone silent is a gap.** A repository that uses SHA-256 object names has names of 64
digits. NeuralSurgeon and IntelligenceOS are such repositories. In the file
itself the format is named `chronos-campaign/2`.

| | |
|---|---|
| **Status** | **Draft. Nothing in IntelligenceOS reads this format**, and it changes no posture, gate or verdict. Like version 1, it should be merged only when there is a consumer. |
| **Owner** | Chronos (`Marioiubas/chronos`), ADR-0074. |
| **Read by** | `chronos campaign FILE OBSERVATIONS DIR`, which still reads version 1 too. |
| **Schema** | [`campaign.schema.json`](campaign.schema.json), pinned in [`../../../MANIFEST.json`](../../../MANIFEST.json). |

## What is the same

The schema but for a commit's name, and everything else in version 1's README: the other fields, its rules C1 to C6, what
the command says, and what the first reader must do. There, read
`chronos-campaign/2` for `chronos-campaign/1`. `accepts` is still always
`nothing`, and `pins` is still always `research`.

## What differs

- **`target.revision` and `harness.revision`** have exactly 40 or exactly 64
  lowercase hex digits. Any other length is refused: it is a cut or mistyped name.
- **The two names need not have the same length.** The harness can be in another
  repository than the target.
- **For a program that is run from its source,** such as one in Python, there is no
  built binary. `binary_sha256` is then the digest of the source files as the
  harness ran them, and `archive_sha256` that of the archive they were taken from.
  The harness says how it makes the first one. Version 1 does not mention such programs.
- **A silent check is not an agreement.** If the prediction always has one of the
  following and a run does not, that is a gap, and the campaign is `incomplete`:
  something for a check to judge (the run lacks the check, or calls it
  `not_exercised`); an outcome; a fault that was injected, if the scenario has
  faults. The gap has a kind of its own, `silent`. The run is compared all the same,
  so that a discrepancy in it is still shown. In version 1's rule R6 a `silent` gap
  is therefore, like an `extra` one, not part of the sum. A harness that cannot see
  something says `not_observable`; that is no gap. The schema cannot say this rule,
  so whoever reads the format has to keep it.

## Why it is a new version

Version 1's schema and readers refuse 64 digits. A file that says
`chronos-campaign/1` and that they refuse would be misleading. Files of version 1
stay as they are and need no change. The rule about silent checks would have changed
what version 1's recorded campaigns say, so it is in this version only.

## Fixtures

- `fixtures/valid/neuralsurgeon-run-6f4e202.json` is a real campaign file, with 64
  digits in both names. It is Chronos's `rust/campaigns/neuralsurgeon-run-6f4e202.json`,
  written before any of its runs. A second one, for a later commit, differs in
  nothing that matters to the format and is not copied here.
- `fixtures/valid/computemesh-1.3.0-services.json` is version 1's real file with only
  `schema` changed, so that a name of 40 digits is here too.
- `fixtures/invalid/` breaks one rule each. Version 1's other invalid files are not
  repeated: a test shows that the two schemas differ in nothing but what is said here.

## Changing it

As in [`contracts/README.md`](../../../README.md): it starts with an ADR in
Chronos. A changed meaning is a new version.
