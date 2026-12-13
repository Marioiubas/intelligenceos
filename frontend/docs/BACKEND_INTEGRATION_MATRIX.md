# Backend integration matrix and mock-versus-live report

This file is generated from the capability register, `apps/studio/src/lib/services/capabilities.ts`, which also drives the Studio's maturity badges and its `/capabilities` page. When an engine gains an API, update the register, then regenerate this table.

## Summary

32 capabilities across five engines:

| Maturity | Count | Meaning |
|---|---|---|
| Live | 12 | Real engine output in live mode, verified against a real workspace (see below). |
| Via bridge | 7 | The engine produces it only through its CLI or files. Where the Studio reads it, it does so through its server bridge; otherwise live mode shows *unavailable*. |
| Experimental | 2 | Implemented in the engine and labelled experimental there. |
| Design only | 8 | Designed in the Studio; nothing implements it. Demo mode shows labelled illustrative data; live mode shows *unavailable*. |
| Review-gated | 3 | AegisQ gateway, signed ledger and vault. Designed and blocked on independent human review (P0a, P0b, G-CRYPTO). Not operational and never presented as a protection. |

No capability shows simulated success in live mode. Every capability that is not live renders the reason it is not, and the command or file that would produce the data.

## Verified against a real workspace

On 13 December 2026 the Studio ran in live mode against a local workspace built from the repository's synthetic order-extraction example (by hand, with the same steps `scripts/seed-live-workspace.sh` now runs; the script itself was then run separately against a fresh folder). That workspace had a CodeProof report, two NeuralSurgeon runs and an AegisQ envelope ingested. Release build of `intelos` 0.1.0.

| Bridge call | Result |
|---|---|
| `intelos status` | ok: posture fail, 1 pass, 1 fail, 1 inconclusive |
| `intelos log`, `show` | ok: 5 records |
| `intelos verify` | ok: chain intact, 5 records |
| `intelos models`, `deployments` | ok |
| `intelos usage` | ok: 0 requests (no gateway traffic in that workspace) |
| `intelos policy status` | ok: approved, unsigned |
| `intelos route --class restricted` | ok |
| `intelos.toml` | ok |
| A flag-shaped filter value (`source=--allow-write`) | Dropped by the bridge, not passed to the CLI |

Without the environment variables, every live endpoint returns *unavailable* with the variable to set. Overview and Policy were checked in the browser in live mode. The playground, NeuralSurgeon and report-file paths were exercised only through their unavailable states, because no gateway or `neuralsurgeon open` was running.

## Known gaps

- **Per-day usage.** `intelos usage` reports totals (optionally `--since`), so the economics chart is demo-only. A per-day output from the CLI would make it live.
- **ComputeMesh workers.** There is no status API yet, only the TLS admin protocol. `cmesh status --json` or the planned read-only dashboard API would make the worker table live. Mesh *job outcomes* already reach the ledger.
- **ComputeMesh job detail.** `cmesh job --json` exists on a branch but is not bridged.
- **NeuralSurgeon adapters.** These are listed by `tune list adapters --json` only, which is not served over HTTP.
- **AegisQ probe and policy results.** The bridge reads one scan file (`AEGISQ_REPORT`); probe and policy outputs have no configured file yet.
- **CodeProof normaliser defaults.** A few missing counts (for example `surviving_mutants`) are filled with zero. Unknown should be `null` and shown as unknown.
- **Writes.** By design, the Studio has none. Register-model, policy changes, deploy and rollback generate commands for an operator.

## By engine

### Intelligence OS

| Capability | Maturity | Route | Source in live mode | Blocked by |
|---|---|---|---|---|
| Evidence posture | Live | `/` | intelos status --format json |  |
| Evidence ledger and chain verification | Live | `/ledger` | intelos log / show / verify --format json |  |
| Model registry with weight pins | Live | `/models` | intelos models --format json |  |
| Register a model | Via bridge | `/models` | Writes a [[models]] entry to intelos.toml, then needs policy approval | No write API; the Studio generates the TOML for an operator to apply and approve |
| Routing explanation | Live | `/playground` | intelos route --format json |  |
| Model playground through the gateway | Live | `/playground` | intelos serve: POST /v1/chat/completions (needs INTELOS_GATEWAY_URL) |  |
| Evidence-gated deployments | Live | `/models` | intelos deployments --format json (read); deploy/rollback stay on the CLI |  |
| Signed routing policy | Live | `/policy` | intelos policy status --format json |  |
| Usage and owned share | Live | `/economics` | intelos usage --format json |  |
| Cost model and routing optimisation | Design only | `/economics` | Needs per-task frontier comparison runs (ROADMAP next #1) |  |
| Agent Studio | Design only | `/agents` | agent_contract evidence is specified (INTEGRATION_SPEC §7.2) but not built |  |
| Knowledge Engine | Design only | `/knowledge` | No retrieval component exists in any repository yet |  |
| Workflow Engine | Design only | `/workflows` | Planned after agents; no runtime exists |  |
| API keys and SDK | Design only | `/developer` | Gateway token is one env var today; scoped keys are not implemented |  |
| Organization, members and SSO | Design only | `/settings` | Team features wait for the pilot (ROADMAP next #5) |  |

### ComputeMesh

| Capability | Maturity | Route | Source in live mode | Blocked by |
|---|---|---|---|---|
| Worker inventory | Via bridge | `/infrastructure` | status_report over the TLS admin protocol; no HTTP or status --json yet, so the Studio shows demonstration data only | ComputeMesh: status --json (open) or the planned read-only dashboard API |
| Jobs and tasks | Via bridge | `/infrastructure` | job --json exists on branch claude/intelos-integration but is not read by the Studio yet; mesh outcomes do reach the live ledger via intelos mesh |  |
| GPU utilisation, VRAM and temperature | Design only | `/infrastructure` | Not collected by workers | ComputeMesh roadmap: worker telemetry |
| Connect a computer | Live | `/infrastructure/connect` | cmesh worker -c … -f … -t … (generated command; runs on the new machine) |  |

### NeuralSurgeon

| Capability | Maturity | Route | Source in live mode | Blocked by |
|---|---|---|---|---|
| Training runs and findings | Live | `/training` | neuralsurgeon open: GET /api/runs, /api/run (needs NEURALSURGEON_URL), or runs ingested into the ledger |  |
| Adapters and lineage | Via bridge | `/training` | neuralsurgeon tune list adapters --json; not served over HTTP or read by the Studio yet |  |
| Start or cancel a fine-tune | Design only | `/training` | Training job API (T8) is deferred until IntelligenceOS defines it | NeuralSurgeon T8 |
| Live surgery on a running job | Experimental | `/training` | POST /api/surgery exists and is marked experimental |  |

### CodeProof

| Capability | Maturity | Route | Source in live mode | Blocked by |
|---|---|---|---|---|
| Verification reports | Live | `/evaluations` | report.json via the ledger (intelos ingest codeproof) or CODEPROOF_REPORT |  |
| Signed report checks | Live | `/evaluations` | check-proof result recorded with each ingest |  |
| Agent contract checks | Experimental | `/agents` | codeproof eval agent exists; not yet wired into intelos |  |

### AegisQ

| Capability | Maturity | Route | Source in live mode | Blocked by |
|---|---|---|---|---|
| Cryptographic inventory (CBOM) | Via bridge | `/security` | aegisq scan -f json, read from AEGISQ_REPORT; no API. Starting inventory to verify, not an audit |  |
| TLS and SSH key-exchange probe | Via bridge | `/security` | aegisq probe --allow-list; certificates recorded, not trust-validated. Not read by the Studio yet |  |
| Migration policy check | Via bridge | `/security` | aegisq policy check -f json; policy packs are UNREVIEWED. Not read by the Studio yet |  |
| Privacy gateway (egress, DLP, pseudonymisation) | Review-gated | `/security/gateway` | Design only (privacy-architecture.md, pseudonymization-dlp.md); no code | P0a human review of the threat model and designs; P0b independent implementation review; G-CRYPTO for pseudonymisation |
| Signed audit ledger | Review-gated | `/security/audit` | Design only (vault-and-ledger.md, part 2); no code | P0a design review, then G-CRYPTO independent cryptographic review of tags, chaining and signed checkpoints |
| Vault and key management | Review-gated | `/vault` | Design only (vault-and-ledger.md, part 1); no code | P0a design review, P0b implementation review and G-CRYPTO for envelope encryption and key release |
