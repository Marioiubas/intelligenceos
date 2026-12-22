# Backend integration matrix and mock-versus-live report

The tables in this file are generated from the capability register, `apps/studio/src/lib/services/capabilities.ts`, which also drives the Studio's maturity badges and its `/capabilities` page. When an engine gains an API, update the register, then run `pnpm gen:matrix` in `frontend/` (`pnpm gen:matrix --check` fails if the tables are stale). The prose sections are written by hand.

## Summary

<!-- BEGIN:generated summary -->
52 capabilities across 7 engines:

| Maturity | Count | Meaning |
|---|---|---|
| Live | 16 | Real engine output in live mode, through the control API (`intelos api`) or the CLI bridge. See below for what has been verified against a real workspace and what has not. |
| Via bridge | 15 | The engine produces it only through its CLI or files. Where the Studio reads it, it does so through its server bridge; otherwise live mode shows *unavailable*. |
| Experimental | 4 | Implemented in the engine and labelled experimental there. |
| Design only | 13 | Designed in the Studio; nothing implements it. Demo mode shows labelled illustrative data; live mode shows *unavailable*. |
| Review-gated | 4 | AegisQ gateway, signed ledger and vault. Designed and blocked on independent human review (P0a, P0b, G-CRYPTO). Not operational and never presented as a protection. |
<!-- END:generated summary -->

No capability shows simulated success in live mode. Every capability that is not live renders the reason it is not, and the command or file that would produce the data. A deployment write that the control API refuses is shown as a refusal, with the server's reason verbatim.

## Two live backends

Live mode reads the Intelligence OS control plane through one of two server-side backends. Pages do not know which; Settings shows it.

| Backend | Selected when | Reads | Writes |
|---|---|---|---|
| Control API (`intelos api`, `docs/CONTROL_API.md`) | `INTELOS_API_URL` is set on the Studio server | `GET /api/v1/{status,records,records/{seq},verify,models,deployments,usage,policy,route}` with `Authorization: Bearer $INTELOS_API_TOKEN` and `x-intelos-actor: studio` | Deploy and roll back an alias, when `/api/v1/health` reports `writes_enabled` and the Studio has the token |
| CLI bridge | `INTELOS_API_URL` is not set | `intelos <cmd> --format json` for the same allow-list | None. The Studio generates the command for an operator |

Both feed the same Zod schemas, so a shape drift in either fails loudly. Only the control API's usage report has `by_day`, which drives the per-day economics chart.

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

## Control API: verified against a real server

On 14 December 2026 the production Studio build ran in live mode against a real `intelos api` (debug build of this repository, `INTELOS_API_TOKEN` set) over a synthetic workspace. That workspace used a local stand-in OpenAI-compatible model server: `qwen-small` (owned, evaluation passes), `qwen-sloppy` (owned, evaluation fails) and `frontier-xl` (external, passes), plus four gateway requests. In a browser:

| Step | Result |
|---|---|
| Deploy `orders → qwen-sloppy` | Refused verbatim: "not deploying qwen-sloppy for order-extraction: evaluation #3 is fail"; no ledger record written |
| Deploy `orders → qwen-small` | Recorded as ledger #10, deployments panel refreshed |
| Roll back `orders` | Recorded as ledger #11, back to `frontier-xl` |
| `/economics` | Totals and the per-day chart from `by_day` |
| `/`, `/ledger`, `/policy`, `/settings` | Rendered without page errors |
| `intelos verify` afterwards | Chain intact, 11 records |

The model server was a stand-in, not a real model. The Playwright suite in `apps/studio/e2e/control-api.spec.ts` still runs against the stub, `apps/studio/e2e/fixtures/control-api-stub.mjs`, so CI does not need a Rust build; the Rust contract tests are in `tests/platform.rs` (`api_*`).

## Known gaps

- **Per-day usage with the CLI bridge.** `intelos usage` reports totals (optionally `--since`), so with the CLI bridge the economics chart is unavailable. Through the control API, `by_day` splits each day into owned and elsewhere only, so live mode does not show the confidential/external split that demo mode illustrates.
- **Policy file with the control API.** The API has no endpoint for `intelos.toml`, so the policy page's file view still reads `$INTELOS_WORKSPACE/intelos.toml` and shows *unavailable* when only `INTELOS_API_URL` is set.
- **ComputeMesh workers.** There is no status API yet, only the TLS admin protocol. `cmesh status --json` or the planned read-only dashboard API would make the worker table live. Mesh *job outcomes* already reach the ledger.
- **ComputeMesh job detail.** `cmesh job --json` exists on a branch but is not bridged.
- **NeuralSurgeon adapters.** These are listed by `tune list adapters --json` only, which is not served over HTTP.
- **AegisQ probe and policy results.** The bridge reads one scan file (`AEGISQ_REPORT`); probe and policy outputs have no configured file yet.
- **CodeProof normaliser defaults.** A few missing counts (for example `surviving_mutants`) are filled with zero. Unknown should be `null` and shown as unknown.
- **Writes.** The only writes are deploy and rollback, through the control API, with its token, from a same-origin Studio page after a confirmation step. Register-model, policy approval, promote and waivers are not exposed by the control API and stay generated commands for an operator.

## By engine

<!-- BEGIN:generated by-engine -->
### Intelligence OS

| Capability | Maturity | Route | Source in live mode | Blocked by |
|---|---|---|---|---|
| Evidence posture | Live | `/` | intelos api GET /api/v1/status, or the CLI bridge: intelos status --format json |  |
| Evidence ledger and chain verification | Live | `/ledger` | intelos api GET /api/v1/records, /records/{seq}, /verify, or the CLI bridge: intelos log / show / verify --format json |  |
| Model registry with weight pins | Live | `/models` | intelos api GET /api/v1/models (no weight hashing), or the CLI bridge: intelos models --format json |  |
| Register a model | Via bridge | `/models` | Writes a [[models]] entry to intelos.toml, then needs policy approval | The control API deliberately does not expose registration or approval; the Studio generates the TOML for an operator to apply and approve |
| Routing explanation | Live | `/playground` | intelos api GET /api/v1/route, or the CLI bridge: intelos route --format json |  |
| Model playground through the gateway | Live | `/playground` | intelos serve: POST /v1/chat/completions (needs INTELOS_GATEWAY_URL) |  |
| Evidence-gated deployments | Live | `/models` | intelos api GET /api/v1/deployments, or the CLI bridge: intelos deployments --format json |  |
| Deploy and roll back an alias | Live | `/models` | intelos api POST /api/v1/deployments and /api/v1/deployments/{alias}/rollback (needs INTELOS_API_URL and INTELOS_API_TOKEN; same evidence gates as the CLI). With the CLI bridge or writes disabled, the Studio generates the command instead. Verified against a real intelos api on 14 Dec 2026 (synthetic workspace) |  |
| Signed routing policy | Live | `/policy` | intelos api GET /api/v1/policy, or the CLI bridge: intelos policy status --format json |  |
| Usage and owned share | Live | `/economics` | intelos api GET /api/v1/usage, or the CLI bridge: intelos usage --format json |  |
| Requests per day | Live | `/economics` | by_day in intelos api GET /api/v1/usage (owned versus elsewhere, refused). The CLI bridge has no per-day series, so the chart is unavailable there. Verified against a real intelos api on 14 Dec 2026 (synthetic workspace) |  |
| Cost model and routing optimisation | Design only | `/economics` | Needs per-task frontier comparison runs (ROADMAP next #1) |  |
| Agent contract evidence | Live | `/agents` | intelos agent check records agent_contract evidence (INTEGRATION_SPEC §7.2); the Studio reads it through intelos api GET /api/v1/records?kind=agent_contract, or the CLI bridge: intelos log --kind agent_contract --format json. Checks recorded traces only; there is no harness that records them yet. On PR #8 (unmerged) until it is merged |  |
| Agent Studio | Design only | `/agents` | Agent definitions, tools and knowledge are designed here; no agent runtime exists |  |
| Knowledge Engine | Design only | `/knowledge` | No retrieval component exists in any repository yet |  |
| Workflow Engine | Design only | `/workflows` | Planned after agents; no runtime exists |  |
| API keys and SDK | Design only | `/developer` | Gateway token is one env var today; scoped keys are not implemented |  |
| Organization, members and SSO | Design only | `/settings` | Team features wait for the pilot (ROADMAP next #5) |  |

### ComputeMesh

| Capability | Maturity | Route | Source in live mode | Blocked by |
|---|---|---|---|---|
| Worker inventory | Design only | `/infrastructure` | The Studio shows demonstration data only. cmesh status --json (computemesh.cli/v1) exists on the unmerged pivot/services branch (ComputeMesh draft PR #8); the released 1.2.1 has no JSON output | ComputeMesh PR #8 merged and released, then a Studio reader |
| Jobs and tasks | Via bridge | `/infrastructure` | Mesh outcomes reach the live ledger via intelos mesh and intelos eval --mesh. The Studio does not read cmesh job --json, which exists only on the unmerged pivot/services branch (computemesh.cli/v1) |  |
| GPU utilisation, VRAM and temperature | Design only | `/infrastructure` | Not collected by workers | ComputeMesh roadmap: worker telemetry |
| Connect a computer | Via bridge | `/infrastructure/connect` | The Studio generates the cmesh worker -c … -f … -t … command for the new machine; no engine response confirms the join |  |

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
| Agent contract checks | Experimental | `/agents` | codeproof eval agent exists; its output is not ingested yet. intelos agent check implements the same contract kinds natively |  |

### AegisQ

| Capability | Maturity | Route | Source in live mode | Blocked by |
|---|---|---|---|---|
| Cryptographic inventory (CBOM) | Via bridge | `/security` | aegisq scan -f json, read from AEGISQ_REPORT; no API. Starting inventory to verify, not an audit |  |
| TLS and SSH key-exchange probe | Via bridge | `/security` | aegisq probe --allow-list; certificates recorded, not trust-validated. Not read by the Studio yet |  |
| Migration policy check | Via bridge | `/security` | aegisq policy check -f json; policy packs are UNREVIEWED. Not read by the Studio yet |  |
| Data-policy engine (lint, resolve, test) | Experimental | `/security` | aegisq policy lint/resolve/test, data policy schema v2, behind the experimental-data-policy feature on dev/2.x (1.1.0-dev) only; UNREVIEWED; not read by the Studio | AegisQ G-SEC review; P0a/P0b before any gateway use |
| AI bill of materials (scan --ai) | Experimental | `/security` | aegisq scan --ai behind the experimental-ai feature on dev/2.x only; not read by the Studio | AegisQ G-SEC review |
| Signed scan reports (attest, verify) | Review-gated | `/security` | aegisq attest/verify behind experimental-signing; G-CRYPTO review requested changes (AQ-11, AQ-12) | G-CRYPTO |
| Privacy gateway (egress, DLP, pseudonymisation) | Review-gated | `/security/gateway` | Design only (privacy-architecture.md, pseudonymization-dlp.md); no code | P0a human review of the threat model and designs; P0b independent implementation review; G-CRYPTO for pseudonymisation |
| Signed audit ledger | Review-gated | `/security/audit` | Design only (vault-and-ledger.md, part 2); no code | P0a design review, then G-CRYPTO independent cryptographic review of tags, chaining and signed checkpoints |
| Vault and key management | Review-gated | `/vault` | Design only (vault-and-ledger.md, part 1); no code | P0a design review, P0b implementation review and G-CRYPTO for envelope encryption and key release |

### Sandbox

| Capability | Maturity | Route | Source in live mode | Blocked by |
|---|---|---|---|---|
| Sandboxed sessions, denials and tool calls | Via bridge | `/ledger?source=sandbox` | intelos sandbox imports broker evidence (broker.evidence/v1) into the ledger: per session, decision counts by reason, hosts, MCP tools, approvals and exec outcomes; unverified audit chains are inconclusive |  |
| Credential metadata | Via bridge | `/ledger?source=sandbox` | Credential names and use counts per session from broker evidence; values stay in the broker and never reach the Studio |  |
| Broker host, sandbox layers and enforced limits | Via bridge | `/ledger?source=sandbox` | broker capabilities --json via intelos sandbox; limits the broker does not enforce (for example GPUs, process counts, memory on macOS) are recorded as unsupported |  |
| Approve a pending tool call | Design only | `/ledger?source=sandbox` | Per-call approvals are granted at the broker (its own approval flow); the Studio only shows requested and granted counts | No Studio write path to the broker; adding one needs its own security review |
| Live session stream | Design only | `/ledger?source=sandbox` | Evidence is imported on demand by intelos sandbox; the broker has no push or HTTP API |  |

### Chronos

| Capability | Maturity | Route | Source in live mode | Blocked by |
|---|---|---|---|---|
| Simulation evidence and its own verdict | Live | `/ledger?source=chronos` | chronos envelope writes chronos.simulation-evidence/1 envelopes; intelos ingest envelope records them, and posture (GET /api/v1/status) reports them in groups.simulation, apart from the operational verdict |  |
| Gate a release on simulation regressions | Live | `/ledger?source=chronos` | intelos gate -r chronos or -r chronos/simulation:MODEL/NAME; a gate without requirements uses operational evidence only |  |
| Simulation run: invariants, violations and replay command | Via bridge | `/ledger?source=chronos` | Chronos scenario bundles (manifest, trace, invariant report) on disk; not read by the Studio yet, which shows the envelope's summary from the ledger | Reliability Studio views and a bundle store: their own reviewed milestone |
| Simulation timeline in logical ticks | Via bridge | `/ledger?source=chronos` | The bundle's trace (JSON lines, logical ticks only, never wall time); not read by the Studio yet | Reliability Studio views and a bundle store: their own reviewed milestone |
| Simulated topology and fault map | Via bridge | `/ledger?source=chronos` | Nodes, links and faults from the bundle's trace and scenario file; not read by the Studio yet | Reliability Studio views and a bundle store: their own reviewed milestone |
| Fault-space exploration results | Via bridge | `/ledger?source=chronos` | chronos explore bundles (runs and cells tables); the info record and its cells are in the ledger, the tables are not read by the Studio yet | Reliability Studio views and a bundle store: their own reviewed milestone |
| Counterexample minimization | Via bridge | `/ledger?source=chronos` | chronos minimize bundles (steps table, minimized scenario); the info record is in the ledger, the steps are not read by the Studio yet | Reliability Studio views and a bundle store: their own reviewed milestone |
| Replay a run in the browser | Design only | `/ledger?source=chronos` | Replay is chronos replay on the command line; the Studio runs nothing and has no replay view |  |
| Scenario editor | Design only | `/ledger?source=chronos` | Scenarios are chronos-scenario/1 files written by hand; no editor exists |  |
<!-- END:generated by-engine -->
