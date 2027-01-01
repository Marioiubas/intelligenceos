# Integration inventory v2

**Written:** 2026-12-25, against IntelligenceOS `d6717c7`. **Updated** the same
day, after PR 12 was merged (`2e02f52`), and on 2026-12-27 for CodeProof
1.0.0-rc.10 and the state of PRs 15 and 17.
**Machine-readable:** [`integration-inventory-v2.json`](integration-inventory-v2.json), checked by `tests/integration_inventory.rs`.

This is an engineering inventory. It has no authority: it accepts nothing and
changes no pin, contract or verdict. When this was written Alpha 001 was not
accepted. The owner accepted its revision 6 on 2026-12-31
([details](ALPHA_001_ACCEPTANCE.md)). Its
[lock](noetform.lock.yaml) and [matrix](NOETFORM_INTEGRATION_MATRIX.md) stay
as the record of what the pilot used.

## Main findings

1. **A simulated pass opened the release gate.** One Chronos simulation
   envelope was enough for `intelos gate` to exit 0 with posture PASS.
   [PR 12](https://github.com/Marioiubas/intelligenceos/pull/12) fixed this:
   simulation evidence has its own verdict, and the gate exits 3.
2. **Two readers passed engine output of a version they do not know.** Fixed
   together with this inventory. A CodeProof report or a NeuralSurgeon run
   with an unknown version is now at best `inconclusive`. So is a
   NeuralSurgeon run whose status is not `ok`.
3. **Studio showed any JSON as an AegisQ report.** Fixed too: it refuses
   another tool or `schema_version`, and says when a scan was incomplete.
4. **`codeproof export intelos` could never pass our gate.** For a
   verification report, CodeProof bound the SHA-256 of the report's canonical
   JSON, not of the file's bytes as the [spec](../docs/INTEGRATION_SPEC.md)
   says, so the record was stale at once. Fixed in CodeProof 1.0.0-rc.9.
   Checked with 1.0.0-rc.10 (`2bcf0c0`): the gate exits 0 on a fresh export,
   and 3 after the report is edited.
5. **CI never tests a real ComputeMesh.** `evaluation_on_a_real_computemesh`
   prints "skipped" and counts as passed unless `INTELOS_ITEST_CMESH` is set,
   and CI does not set it. It passed here with 1.5.1.

## Engines

"Not merged" means the revision is only on a development branch. It is not a
release.

| Engine | Revision | Version | Default branch | Alpha 001 lock |
|---|---|---|---|---|
| ComputeMesh | `c38fc0f` | 1.5.1 | merged, tag `v1.5.1` | `0a8c35c` |
| CodeProof | `5be56a9` | 1.0.0-rc.8 | merged, no tag | v0.32.0 |
| Sandbox | `af65c4d` | 0.1.0 | merged, no tags | `1893840` |
| NeuralSurgeon | `a48c26c` | – | **not merged** | `ccb263f` |
| AegisQ | `debddad` | 1.1.0-dev | **not merged** | `bb412bc` |
| Chronos | `f3989e5` | – | **not merged** | `441e6fb` |
| Constellation | `facb0dd` | 0.1.0 | **not merged** | `e17169a` |

## What IntelligenceOS reads

"Real binary" means that output of the engine at the revision above went
through our reader on 2026-12-25, on one Linux x86_64 machine. These are
developer runs, not independent acceptance evidence.

| Interface | Reader | Evidence | Unknown version |
|---|---|---|---|
| ComputeMesh `computemesh.cli/v1` | `intelos mesh`, `eval --mesh` | Real binary: success, failure and two kinds of cancellation | inconclusive |
| CodeProof report 0.4 to 0.8 | `ingest codeproof` | Real binary: report 0.8.3 passes, an edited one is inconclusive | inconclusive (**fixed**) |
| CodeProof `export intelos` | `ingest envelope` | Real binary: passes the gate from 1.0.0-rc.9 on (finding 4) | refused |
| NeuralSurgeon run format 1 | `ingest neuralsurgeon` | Real binary: a run with a known bug fails | inconclusive (**fixed**) |
| Sandbox `broker.evidence/v1` and capabilities | `intelos sandbox` | Real binary: success, failure, timeout and refusals | refused |
| Chronos `chronos.simulation-evidence/1` | `ingest envelope`, with its own verdict | Fixtures only: Chronos wrote them, but its writer is on an unmerged branch | inconclusive |
| AegisQ `aegisq-report.v1` | Studio, display only | Real binary: a scan with two findings | refused (**fixed**) |

### No reader

| Interface | State |
|---|---|
| NeuralSurgeon `intervention/v1`, `promotion-request/v1` | Experimental, on an unmerged branch |
| CodeProof signed gate decisions (1.2.0) | IntelligenceOS does not verify them |
| Sandbox `broker.receipt/v1` | Proposal, unsigned until G-CRYPTO |
| Sandbox `restrictions/v2` | Draft in [PR 15](https://github.com/Marioiubas/intelligenceos/pull/15), needs joint review |
| Chronos campaign | Draft in [PR 17](https://github.com/Marioiubas/intelligenceos/pull/17), no reader |
| Constellation `capability_export/v1` | One Apple M4 measured. No NVIDIA export exists |
| AegisQ gateway | Repository not inspected. Its human gates are open |

## Engine to engine

The Alpha 001 matrix lists both of these as unmerged. They are now on the
default branches, and both ran here against the real broker at `af65c4d`.

| Pair | Result |
|---|---|
| Sandbox → ComputeMesh | ComputeMesh's two broker tests pass. A worker whose broker is missing refuses to start |
| Sandbox → CodeProof | `verify --exec-mode brokered` ran in the broker, as its audit log shows. Without a broker it refuses to run on the host |

## Gaps

- **Isolation tier.** ComputeMesh reports `isolation` and `broker_policy` for
  each job since 1.4. IntelligenceOS does not record them, so its record does
  not say whether a job ran in the sandbox.
- **Envelopes are trusted.** `ingest envelope` does not run `check-proof`, and
  a newer envelope replaces the result of `ingest codeproof` for the same
  subject. A hand-written `pass` without bindings opened the gate here.
- **Studio's CodeProof page** shows the report's own verdict. It checks neither
  the schema version nor the proof.
- **Engine binaries are not pinned.** `intelos` runs whichever `cmesh`,
  `codeproof` or `broker` it is pointed at.

## Order of the open pull requests

PR 12, which both build on, is merged.

1. **PR 15**: joint AegisQ, Sandbox and IntelligenceOS review of the authority
   semantics. It was refreshed from Sandbox `126c2ca`; on 2026-12-27 it matched
   Sandbox's main except for its own note on the source. Its CI passes.
2. **PR 17**: its own text says not to merge it before IntelligenceOS reads the
   campaign format. Its CI passes.

## Not tested

- Two machines, a GPU, or the NVIDIA PC.
- The engines' own test suites, apart from the two ComputeMesh tests above.
- ComputeMesh jobs with `--isolation broker` started through `intelos`.
