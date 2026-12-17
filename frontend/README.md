# Intelligence OS frontend

Two Next.js apps and one shared package, in a pnpm workspace:

| Path | What it is | Port |
|---|---|---|
| `apps/studio` | **Intelligence OS Studio**, the private client app. Runs against demonstration data or a real local workspace. | 3100 |
| `apps/site` | The public company website. Static; reads nothing from the engines. | 3200 |
| `packages/brand` | Design tokens, the mark, the wordmark and the engine list. Shared by both apps. | |

```bash
pnpm install
pnpm --dir apps/studio dev     # http://localhost:3100
pnpm --dir apps/site dev       # http://localhost:3200
```

The documents in [`docs/`](docs/) explain the product, the design system, the architecture, every route, and what is live against the engines and what is not:

- [PRODUCT_DESIGN.md](docs/PRODUCT_DESIGN.md)
- [DESIGN_SYSTEM.md](docs/DESIGN_SYSTEM.md)
- [FRONTEND_ARCHITECTURE.md](docs/FRONTEND_ARCHITECTURE.md)
- [ROUTE_MAP.md](docs/ROUTE_MAP.md)
- [BACKEND_INTEGRATION_MATRIX.md](docs/BACKEND_INTEGRATION_MATRIX.md), which also holds the mock-versus-live report.

## Demo mode and live mode

The Studio starts in **demo mode**. All demo data is synthetic, belongs to a fictional organisation and is labelled as demonstration data on every page.

Switch to **live mode** with the toggle in the top bar. Live mode reads real engine output through the Studio's server-side bridge (`/api/live/*`). With `INTELOS_API_URL` set, it reads the control plane from `intelos api` (see `docs/CONTROL_API.md` at the repository root) and can deploy and roll back an alias there, after a confirmation step; the server applies the evidence gates and its refusals are shown verbatim. Without it, it runs the read-only `intelos` commands and never writes. Anything the bridge cannot reach shows as *unavailable* with the reason. Nothing falls back to demo data.

To try live mode against a fresh local workspace built from the repository's synthetic order-extraction example:

```bash
cargo build --release                       # from the repository root
frontend/scripts/seed-live-workspace.sh /tmp/intelos-live
INTELOS_BIN=$PWD/target/release/intelos INTELOS_WORKSPACE=/tmp/intelos-live pnpm --dir frontend/apps/studio dev
```

The seed script can also ingest a CodeProof report, a NeuralSurgeon run or an AegisQ evidence envelope (`--codeproof`, `--neuralsurgeon`, `--envelope`).

### Environment variables (Studio only, all optional)

| Variable | Used for |
|---|---|
| `INTELOS_API_URL` | A running `intelos api`, e.g. `http://127.0.0.1:8788`. When set, live reads of the control plane, and deploy/rollback, go through it instead of the CLI. |
| `INTELOS_API_TOKEN` | The token `intelos api` was started with. Sent as a Bearer token from the server only. Without it the API serves reads on loopback but refuses writes. |
| `INTELOS_BIN` | Path to the `intelos` binary. Used for live reads, together with `INTELOS_WORKSPACE`, when `INTELOS_API_URL` is not set. |
| `INTELOS_WORKSPACE` | Workspace directory for every `intelos` read and for `intelos.toml`. |
| `INTELOS_GATEWAY_URL` | A running `intelos serve`, for the playground. |
| `INTELOS_GATEWAY_TOKEN` | The gateway token, if `gateway.token_env` is set. Sent from the server only. |
| `NEURALSURGEON_URL`, `NEURALSURGEON_TOKEN` | A running `neuralsurgeon open`, for training runs. |
| `CODEPROOF_REPORT` | A CodeProof `report.json`, read directly. Ingested reports reach the Studio through the ledger anyway. |
| `AEGISQ_REPORT` | An `aegisq scan -f json` output file. |

None of these variables is exposed to the browser.

### Public demo build

Set `NEXT_PUBLIC_STUDIO_DEMO_ONLY=1` at build time to build a Studio that runs on demonstration data only. The live toggle is removed and `/api/live/*` answers 404, even if engine variables are set. The `intelligenceos-demo` Vercel project builds it this way and is public; the `intelligenceos-studio` project stays behind Vercel Authentication.

## Checks

```bash
pnpm --dir apps/studio typecheck && pnpm --dir apps/site typecheck
pnpm --dir apps/studio lint && pnpm --dir apps/site lint
pnpm --dir apps/studio build && pnpm --dir apps/site build
pnpm --dir apps/studio test:e2e && pnpm --dir apps/site test:e2e   # Playwright smoke tests
pnpm gen:matrix --check                                             # integration matrix matches capabilities.ts
```

The Studio's e2e suite has two projects: `smoke` (no engine configured) and `control-api`, which starts a stub of `intelos api` (`apps/studio/e2e/fixtures/control-api-stub.mjs`) and a second Studio on port 3111 pointed at it.

## Before the site is published

- Set `RESEND_API_KEY`, `PILOT_INBOX` and `PILOT_FROM` on the site's Vercel project so the pilot form can email applications. Until then the form says online applications aren't open and sends nothing.
- Fill in `SITE.founder` in `apps/site/src/lib/site.ts` to show the founder block on /company.
- The site links only to public engine repositories: ComputeMesh, NeuralSurgeon and CodeProof. AegisQ and Intelligence OS stay private, and the site says so.
