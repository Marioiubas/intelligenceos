# Integration inventory v2

**Written:** 2026-12-25, against IntelligenceOS `d6717c7`.
**Machine-readable:** [`integration-inventory-v2.json`](integration-inventory-v2.json), checked by `tests/integration_inventory.rs`.

This is an engineering inventory. It has no authority: it accepts nothing and
changes no pin, contract or verdict. Alpha 001 is still **not accepted**. Its
[lock](noetform.lock.yaml) and [matrix](NOETFORM_INTEGRATION_MATRIX.md) stay
as the record of what the pilot used.

## Main findings

1. **A simulated pass opens the release gate.** On the default branch, one
   Chronos simulation envelope is enough for `intelos gate` to exit 0 with
   posture PASS. [PR 12](https://github.com/Marioiubas/intelligenceos/pull/12)
   fixes this: with the same file, its gate exits 3. It needs human review.
2. **Two readers passed engine output of a version they do not know.** Fixed
   together with this inventory. A CodeProof report or a NeuralSurgeon run
   with an unknown version is now at best `inconclusive`. So is a
   NeuralSurgeon run whose status is not `ok`.
3. **Studio showed any JSON as an AegisQ report.** Fixed too: it refuses
   another tool or `schema_version`, and says when a scan was incomplete.
4. **`codeproof export intelos` can never pass our gate.** For a verification
   report, CodeProof puts the SHA-256 of the report's canonical JSON in
   `detail.binds.files`. IntelligenceOS hashes the file's bytes, as its
   [spec](../docs/INTEGRATION_SPEC.md) says, so the record is stale as soon as
   it is made. The gate stays closed, which is safe. The fix belongs in
   CodeProof. `intelos ingest codeproof` is not affected.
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
| CodeProof `export intelos` | `ingest envelope` | Real binary: accepted, but stale at once (finding 4) | refused |
| NeuralSurgeon run format 1 | `ingest neuralsurgeon` | Real binary: a run with a known bug fails | inconclusive (**fixed**) |
| Sandbox `broker.evidence/v1` and capabilities | `intelos sandbox` | Real binary: success, failure, timeout and refusals | refused |
| AegisQ `aegisq-report.v1` | Studio, display only | Real binary: a scan with two findings | refused (**fixed**) |

### No reader

| Interface | State |
|---|---|
| NeuralSurgeon `intervention/v1`, `promotion-request/v1` | Experimental, on an unmerged branch |
| CodeProof signed gate decisions (1.2.0) | IntelligenceOS does not verify them |
| Sandbox `broker.receipt/v1` | Proposal, unsigned until G-CRYPTO |
| Sandbox `restrictions/v2` | Draft in [PR 15](https://github.com/Marioiubas/intelligenceos/pull/15), needs joint review |
| Chronos `chronos.simulation-evidence/1` | Reader in PR 12. Until then see finding 1 |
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
- **Refused launches look like running ones.** When the broker refuses at
  launch, its evidence also lists that attempt without an end, and `intelos`
  shows it as "exec running". The refusal itself is recorded as inconclusive.
- **Studio's CodeProof page** shows the report's own verdict. It checks neither
  the schema version nor the proof.
- **Engine binaries are not pinned.** `intelos` runs whichever `cmesh`,
  `codeproof` or `broker` it is pointed at.

## Order of the open pull requests

1. **PR 12**: separates operational and simulation evidence.
2. **PR 15**: joint AegisQ, Sandbox and IntelligenceOS review of the authority
   semantics. Its CI failed at `cargo fmt --check` on 2026-12-20, so its tests
   did not run there.
3. **PR 17**: based on PR 12. Its own text says not to merge it before
   IntelligenceOS reads the campaign format. Its last CI run was cancelled.

On 2026-12-25 PR 15 and PR 17 each merged with PR 12 without a text conflict,
and so did this change. After PR 12 is merged, remove `#[ignore]` from
`chronos_unknown_contract_never_passes_the_gate`.

## Not tested

- Two machines, a GPU, or the NVIDIA PC.
- The engines' own test suites, apart from the two ComputeMesh tests above.
- ComputeMesh jobs with `--isolation broker` started through `intelos`.
