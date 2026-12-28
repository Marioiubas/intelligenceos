# `chronos.campaign/2` (draft, no consumer yet)

[Version 1](../1/README.md) with one difference: **a commit's name may have 40 or
64 hex digits.** A repository that uses SHA-256 object names has names of 64
digits. NeuralSurgeon and IntelligenceOS are such repositories. In the file
itself the format is named `chronos-campaign/2`.

| | |
|---|---|
| **Status** | **Draft. Nothing in IntelligenceOS reads this format**, and it changes no posture, gate or verdict. Like version 1, it should be merged only when there is a consumer. |
| **Owner** | Chronos (`Marioiubas/chronos`), ADR-0074. |
| **Read by** | `chronos campaign FILE OBSERVATIONS DIR`, which still reads version 1 too. |
| **Schema** | [`campaign.schema.json`](campaign.schema.json), pinned in [`../../../MANIFEST.json`](../../../MANIFEST.json). |

## What is the same

Everything else in version 1's README: the other fields, its rules C1 to C6, what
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

## Why it is a new version

Version 1's schema and readers refuse 64 digits. A file that says
`chronos-campaign/1` and that they refuse would be misleading. Files of version 1
stay as they are and need no change.

## Fixtures

- `fixtures/valid/` holds version 1's real file with only `schema` changed.
  **There is no real file with 64 digits yet.** The first one will be
  NeuralSurgeon's campaign, and it belongs here before anything is merged. Until
  then a test makes the longer names from this file.
- `fixtures/invalid/` breaks one rule each. Version 1's other invalid files are not
  repeated: a test shows that the two schemas differ in nothing but what is said here.

## Changing it

As in [`contracts/README.md`](../../../README.md): it starts with an ADR in
Chronos. A changed meaning is a new version.
