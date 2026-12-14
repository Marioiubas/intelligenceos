# Route map

Maturity is the weakest capability a page shows (see `/capabilities`). **Live** reads real engine output in live mode. **Bridge** means the engine has the data only through its CLI or files. **Design only** means nothing implements it yet, and the page shows illustrative data marked as such. **Review-gated** means designed and blocked on independent review.

## Studio (`apps/studio`, port 3100)

Keyboard: `⌘K`, `Ctrl K` or `/` opens the command palette. `g` then a letter jumps: `o` overview, `m` models, `p` playground, `t` training, `e` evaluations, `i` infrastructure, `s` security, `l` ledger.

| Route | Page | Maturity | Capabilities (register ids) | Live data from |
|---|---|---|---|---|
| `/` | Overview: evidence posture, deployments, owned share, recent records | Live | posture, deployments, usage, ledger | `intelos status`, `deployments`, `usage`, `log` |
| `/models` | Model registry, weights pins, locations; register-model dialog; deploy and roll back an alias | Live | models, register-model, deployments, deploy | `intelos models`, `deployments`; writes `POST /api/v1/deployments`, `/api/v1/deployments/{alias}/rollback` (control API only) |
| `/models/[name]` | One model: evaluations per task, deployments, evidence | Live | models, deployments | `intelos models`, `deployments`, `log` |
| `/playground` | Send a request through the gateway; route explanation | Live (needs a gateway) | playground, route | `POST /v1/chat/completions`, `intelos route` |
| `/agents` | Agent Studio preview: graph, tools, approvals | Design only | agents, cp-agent | Unavailable in live mode |
| `/knowledge` | Knowledge Engine preview | Design only | knowledge | Unavailable in live mode |
| `/workflows` | Workflow Engine preview: graph | Design only | workflows | Unavailable in live mode |
| `/training` | NeuralSurgeon runs and findings, adapters | Live (runs); bridge (adapters) | ns-runs, ns-adapters, ns-submit, ns-surgery | `neuralsurgeon open` `/api/runs` |
| `/training/[run]` | One run: scalar charts, findings, events | Live | ns-runs | `/api/run?id=` |
| `/evaluations` | CodeProof reports and model evaluations | Live | cp-reports, cp-signatures, cp-agent | Ledger records (`log`), `CODEPROOF_REPORT` |
| `/evaluations/[id]` | One CodeProof report: requirements, findings, limitations | Live | cp-reports, cp-signatures | as above |
| `/infrastructure` | Workers, jobs, mesh evidence; telemetry design | Bridge | mesh-workers, mesh-jobs, mesh-connect, mesh-telemetry | Ledger records from source computemesh; workers unavailable |
| `/infrastructure/connect` | Generate the commands to connect a computer | Live (generated commands) | mesh-connect | No engine call |
| `/infrastructure/jobs/[id]` | One job: task grid, stdout and stderr | Bridge | mesh-jobs | Unavailable in live mode |
| `/security` | AegisQ inventory, endpoints, migration policy | Bridge | aq-inventory, aq-probe, aq-policy, aq-gateway, aq-ledger | `AEGISQ_REPORT`; ledger records from source aegisq |
| `/security/gateway` | AegisQ privacy gateway design | Review-gated | aq-gateway | None |
| `/security/audit` | AegisQ signed audit ledger design | Review-gated | aq-ledger | None |
| `/vault` | AegisQ vault design; lists no keys | Review-gated | aq-vault | None |
| `/ledger` | Every record, filters, day grouping, chain verification (`?verify=1`) | Live | ledger | `intelos log`, `show`, `verify` |
| `/policy` | Where each data class may go, `intelos.toml`, approval state | Live | policy | `intelos policy status`, `route --class`, `intelos.toml` |
| `/economics` | Requests, owned share, provider spend, refusals; requests per day; cost model design | Live (totals; daily series through the control API only); design only (cost model) | usage, usage-daily, economics | `intelos usage`; `by_day` from `GET /api/v1/usage` |
| `/developer` | Gateway samples, headers, MCP config, CI gate; keys and SDK design | Design only (keys) | playground, developer | No engine call |
| `/settings` | Planned organisation features; Studio configuration, including which live backend is in use and whether writes are enabled | Design only (organisation); live (backend) | org | `GET /api/live/backend` (control API `/api/v1/health` when configured) |
| `/capabilities` | Mock versus live report, from the register | Live | all | The register |
| `/design-system` | Tokens and components | n/a | none | None |
| `/api/live/*` | Server-side bridge (not a page) | n/a | n/a | See FRONTEND_ARCHITECTURE.md |

## Site (`apps/site`, port 3200)

| Route | Page | Content source |
|---|---|---|
| `/` | Hero with the gateway illustration; the recorded-run replay and its figures; the four problems; what a pass means; the engines; the pilot steps | `examples/order-extraction/README.md` (run of 8 December 2026), `VISION.md` |
| `/platform` | What the control plane adds; the three locations; gateway headers; CI and MCP | `README.md`, `docs/ARCHITECTURE.md` |
| `/security` | Enforced today versus not guaranteed; AegisQ under review | `docs/THREAT_MODEL.md`, AegisQ `docs/REVIEW_GATES.md` |
| `/pricing` | Hypotheses, not validated; the worked example | `VISION.md` |
| `/company` | Vision, how we work, `#pilot` contact | `VISION.md` |
