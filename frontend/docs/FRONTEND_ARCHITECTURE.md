# Frontend architecture

## Layout

```
frontend/
  package.json, pnpm-workspace.yaml
  packages/brand/        tokens.css, Mark, Wordmark, ENGINES (shared)
  apps/studio/           the client app (Next.js App Router)
  apps/site/             the public site (Next.js App Router, static)
  scripts/               seed-live-workspace.sh
  docs/                  these documents
```

The frontend lives inside the private Intelligence OS repository, as the brief asked. It does not touch the Rust crates. It calls the `intelos` binary as a subprocess from the server side only.

## Stack

| Concern | Choice | Notes |
|---|---|---|
| Framework | Next.js 16 (App Router, Turbopack), React 19, TypeScript | `cacheComponents` on; pages are client components reading through TanStack Query. |
| Styling | Tailwind CSS 4, tokens from `@intelos/brand` | No component library styles; primitives are local. |
| Primitives | Radix (`radix-ui`), `cmdk` for the command palette | |
| Data | TanStack Query 5 and TanStack Table 9 | Table 9 renamed `sortingFn` to `sortFn`. |
| Validation | Zod 4 | Every live response is parsed. A shape mismatch is an error, never a silent default. |
| Charts | ECharts 6, modular imports, SVG renderer | Themed from CSS tokens at runtime. |
| Graphs | React Flow (`@xyflow/react`) | Read-only canvases. |
| Motion | anime.js 5 | Site: page entrances, the hero gateway illustration, the decision replay and the engines diagram. Studio: entrances, count-ups and the posture dial. Reduced motion gets the finished state. |
| Tests | Playwright | Smoke tests per app. |

### Deviations from the brief, and why

- **No Storybook.** The `/design-system` route in the Studio renders every token and component, in both themes, with real props. It cannot drift from the app because it is part of it. Storybook can be added later if a separate component workflow becomes useful.
- **No Monaco.** `@monaco-editor/react` loads the editor from a CDN by default, so the private Studio would contact a third party just to show a config file. Policy files are read-only in the Studio, so a small local `TomlView` (line numbers and highlighting) does the job. The dependency was removed.
- **No shadcn copy-paste layer.** The handful of primitives the Studio needs are written directly on Radix with the system's own tokens, which keeps the colour rules enforceable in one place.

## The service layer

Every page reads data through one typed interface, `StudioApi` (`src/lib/services/contract.ts`). There are two implementations:

- `mock/` returns synthetic demonstration data for a fictional organisation (Northwind Freight).
- `live.ts` calls the Studio's own server-side bridge.

Both return `Sourced<T>`:

```ts
interface Sourced<T> {
  data: T | null;           // null only when unavailable
  source: "demo" | "live" | "unavailable";
  engine: Engine;
  note?: string;            // why unavailable, or what live data was read from
  fetchedAt: string;
}
```

Pages never branch on the mode. They render `source`: a demo banner, a live footnote, or an `Unavailable` panel with the reason. **Live mode never falls back to demo data.** A design-only capability returns `unavailable` in live mode, and in demo mode its illustrative data is labelled.

The mode is chosen with `DataSourceProvider` (`src/lib/data-source.tsx`), saved in `localStorage`, and switched from the top bar. `useStudio(method, args)` (`src/lib/hooks/use-studio.ts`) is a thin TanStack Query wrapper whose query key includes the mode, so switching modes never shows cached data from the other one.

### Schemas

`src/lib/services/schemas.ts` holds Zod schemas written against the engines' real JSON output: `intelos --format json`, CodeProof `report.json`, NeuralSurgeon's `/api/run`, AegisQ `scan -f json`, and ComputeMesh's `status_report`. Normalisers in `live.ts` map engine output to the Studio's types. Known gap: the CodeProof normaliser fills a few missing counts with zero (for example `surviving_mutants`). It should carry `null` for unknown instead; see the integration matrix.

## The live bridge

`src/app/api/live/[...path]/route.ts`, backed by `src/lib/server/bridge.ts` (the CLI bridge) and `src/lib/server/control-api.ts` (the control API client). Both are `server-only`.

When `INTELOS_API_URL` is set, every `GET /api/live/intelos/<cmd>` is answered by the control API (`intelos api`, `docs/CONTROL_API.md`) instead of the CLI: `status` → `/api/v1/status`, `log` → `/api/v1/records`, `show` → `/api/v1/records/{seq}`, `verify`, `models`, `deployments`, `usage`, `policy-status` → `/api/v1/policy`, `route` → `/api/v1/route` (`data_class` becomes `class`). The same per-parameter patterns apply, the responses go through the same Zod schemas, and the browser asks for the same command names, so pages do not change. The client sends `Authorization: Bearer $INTELOS_API_TOKEN` (when set) and `x-intelos-actor: studio`, uses a 15 s timeout for reads and 30 s for writes, parses every body strictly as JSON, and maps the `{"error": {type, message}}` envelope to a typed result. A 401, an unreachable server or a timeout on a read is rendered as *unavailable* with what to configure; other errors as errors. The token is never returned to the browser.

| Request | Does |
|---|---|
| `GET /api/live/intelos/<cmd>` | Runs one of an allow-list of read-only commands (`status`, `log`, `show`, `verify`, `models`, `deployments`, `usage`, `route`, `policy-status`) with `--format json -C $INTELOS_WORKSPACE`. Arguments are passed as an argv array through `execFile`, never through a shell. Each query value must match a per-flag pattern that starts with a word character, so a value cannot be read as another flag. |
| `GET /api/live/policy-file` | Reads `$INTELOS_WORKSPACE/intelos.toml`. |
| `GET /api/live/ns/runs`, `ns/run?id=` | Proxies `neuralsurgeon open` at `$NEURALSURGEON_URL`. |
| `GET /api/live/report/codeproof`, `report/aegisq` | Reads the file at `$CODEPROOF_REPORT` or `$AEGISQ_REPORT`. |
| `GET /api/live/backend` | Which backend live mode uses (`api` with the API host, or `cli`), whether a token is configured (not its value), and whether writes are enabled, from `/api/v1/health` `writes_enabled`. |
| `POST /api/live/control/deployments`, `control/deployments/{alias}/rollback` | Proxies to `POST /api/v1/deployments` and `/api/v1/deployments/{alias}/rollback`. Only when `INTELOS_API_URL` is set; otherwise answers `disabled` and sends nothing. CSRF: requires the `x-studio-write: 1` header, an `Origin` whose host equals the request's host (`x-forwarded-host`, else `host`), `Sec-Fetch-Site: same-origin` when the browser sends it, and a JSON body; anything else is 403 before the API is called. Body fields are validated. A 409 `refused` is returned as a normal `refused` outcome carrying the server's message verbatim; a timeout says the write may or may not have been recorded. |
| `POST /api/live/gateway/chat`, `gateway/route` | Forwards to `intelos serve` at `$INTELOS_GATEWAY_URL` with the data-class and task headers. The gateway enforces policy and records evidence itself. The token stays on the server. |

The CLI bridge has no write commands. It never runs `ingest`, `deploy`, `policy approve` or `mcp --allow-write`. The only writes the Studio can make are deploy and rollback through the control API; the control API itself does not expose registration, policy approval, promote or waivers. Anything else that changes state is generated as a command or a TOML block for an operator to run.

Missing configuration raises `Unavailable` with a message that says what to set. That is a 200 response with `unavailable: true`, rendered as an `Unavailable` panel. Engine errors are 502 and render as errors.

## The capability register

`src/lib/services/capabilities.ts` lists every capability with its engine, maturity, route and basis: the command or file it comes from, or the reason it does not exist yet. Page headers read their maturity badge from it, and `/capabilities` renders all of it. It is the single place to update when an engine gains an API.

## Shell

`components/shell/app-shell.tsx`: a sidebar grouped as in the vertical slice, a top bar with search (command palette), the demo/live toggle and the theme toggle, and a mobile drawer. `nav.ts` is the one list of sidebar routes; the `g`-then-letter shortcuts are mapped in `app-shell.tsx`.

## The site

The site is static and imports nothing from the Studio. Its only interactive part is `DecisionReplay` (client component, `motion`). That component replays the recorded run of 8 December 2026 from constants copied from `examples/order-extraction/README.md`. `src/lib/site.ts` holds the contact address (null until launch) and the navigation.
