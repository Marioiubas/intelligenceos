# Shared integration contracts

Formats that another project produces and IntelligenceOS consumes, kept in one
place, each with a versioned schema, real golden fixtures, invalid fixtures,
semantic documentation, an owner, and SHA-256 pins.

| Contract | Owner (semantics) | Consumer | Posture group |
|---|---|---|---|
| [`chronos.simulation-evidence/1`](chronos/simulation-evidence/1/README.md) | Chronos | `src/contracts.rs` | simulation |
| [`sandbox.restrictive-composition/1`](sandbox/restrictive-composition/1/README.md) (draft, not reviewed) | Sandbox; AegisQ for decisions | none yet | none |

The base format every contract extends, the evidence envelope v1, stays where it
is ([`schemas/evidence-envelope.v1.schema.json`](../schemas/evidence-envelope.v1.schema.json),
owned by IntelligenceOS). The manifest pins its digest; it is not copied.

## Layout

```
contracts/
  MANIFEST.json                     every contract, its owner, and a SHA-256 per file
  <owner>/<contract>/<version>/
    README.md                       what the fields mean, the rules, what it does not claim
    *.schema.json                   JSON Schema (draft 2020-12)
    fixtures/valid/*.json           real outputs of the producer
    fixtures/invalid/*.json         each breaks one rule; MANIFEST.json gives the outcome and reason
```

## Rules

1. **One canonical copy.** A contract's schema and semantics live here and
   nowhere else as an editable file. Producers and consumers refer to it by
   path and SHA-256, not by copying it.
2. **The owner decides the meaning.** A change to `chronos/**` starts as a
   decision in the owning project (for Chronos, an ADR) and is reviewed here as
   a pull request that updates the schema, the fixtures and the pins together.
3. **Pins.** `MANIFEST.json` holds the SHA-256 of every file. The consumer pins
   the schema digest in code (`src/contracts.rs`). Tests fail if a file
   changes without its pins, or if the consumer and the schema disagree about
   any fixture.
4. **Compatibility.** Adding an optional field that no rule reads is
   compatible and keeps the version. Changing what a field means, which status
   a record may carry, or which records a group receives is a new version in a
   new directory. Consumers refuse versions they do not know: an unknown
   version is never placed in a non-operational group.
5. **Fixtures are real.** Valid fixtures are producer output at a recorded,
   clean revision (`MANIFEST.json` → `producer`), not hand-written examples.
   Invalid fixtures are valid ones with one rule broken.
   *Open deviation:* the fixtures of the draft `sandbox.restrictive-composition/1`
   are synthetic, because no producer of data-policy decisions exists. Its
   entry in `MANIFEST.json` says so (`deviation`). The joint review decides
   whether that is acceptable.
6. **Fail closed.** A record that claims a contract and does not satisfy it is
   treated as operational evidence that cannot pass.

## Not here

- **Acceptance contracts and authoritative release pins.** Which contracts and
  digests a release must satisfy is controlled separately by Noetform
  Assurance. Nothing in this directory accepts a release, and a consumer test
  passing is not acceptance.
- **Reviews and sign-offs.** No file here records a review, a signature or an
  approval.
