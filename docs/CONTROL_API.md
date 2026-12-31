# Control-plane API (`intelos api`)

Status: **v1, implemented in this repository** (December 2026). Noetform Studio's live mode uses it.

`intelos serve` is the *data plane*: the OpenAI-compatible gateway that routes inference. `intelos api` is the *control plane*: it reads the ledger and registry, and changes deployments. They are separate processes with separate tokens, so a client that may send inference requests cannot repoint a deployment.

```bash
export INTELOS_API_TOKEN=$(openssl rand -hex 32)
intelos api                      # 127.0.0.1:8788
intelos api --listen 0.0.0.0:8788  # refused unless INTELOS_API_TOKEN is set
```

## Authentication

| Situation | Reads | Writes |
|---|---|---|
| `INTELOS_API_TOKEN` set | `Authorization: Bearer <token>` required | Bearer token required |
| Not set, loopback listener | Open | **Disabled** (403 `writes_disabled`) |
| Not set, non-loopback listener | The server refuses to start | n/a |

The token is compared in constant time. It is a single operator credential, not a user identity. A client may send `x-intelos-actor: <name>`; it is recorded with each write as `declared_actor`, a label the client asserted rather than an authenticated identity.

## Conventions

- JSON in and out. Errors are `{"error": {"type": "<type>", "message": "<text>"}}`, with these types: `unauthorized` (401), `writes_disabled` (403), `bad_request` (400), `not_found` (404), `refused` (409, a safety rule said no), `internal` (500).
- Read responses have the same shape as the CLI command's `--format json` output, so a client written against the CLI bridge can parse them unchanged.
- The server reloads `intelos.toml` for every request. A deployment written through the API is checked against the policy as it is on disk, and that policy must be the approved one.
- A refused write records nothing in the ledger. An accepted write appends one deployment record, exactly as the CLI would, with `"via": "api"` added to its detail.

## Endpoints

### Reads

| Method and path | Same shape as | Notes |
|---|---|---|
| `GET /api/v1/health` | — | `{"ok": true, "version", "workspace", "writes_enabled": bool, "records": n}` |
| `GET /api/v1/status` | `intelos status --format json` | Posture: `verdict` is operational (`verdict_scope`), `groups.operational` and `groups.simulation`, counted per entry by `counted_status` ([POSTURE_GROUPS.md](POSTURE_GROUPS.md)). Query `max_age` (e.g. `7d`) and `source` (display filter: entries only, verdicts unchanged; 400 for an invalid name) optional |
| `GET /api/v1/records` | `intelos log --format json` | Query: `source`, `subject`, `kind`, `status`, `limit` (default 50, max 1000) |
| `GET /api/v1/records/{seq}` | `intelos show <seq> --format json` | 404 if missing |
| `GET /api/v1/verify` | `intelos verify --format json` | Recomputes the hash chain |
| `GET /api/v1/models` | `intelos models --format json` | Without weight hashing (`weights_sha256`/`weights_match` are null) |
| `GET /api/v1/deployments` | `intelos deployments --format json` | `{"current": {alias: Deployment}, "history": [Record]}` |
| `GET /api/v1/usage` | `intelos usage --format json` | Query `since` (e.g. `24h`). Adds `by_day` (below) |
| `GET /api/v1/policy` | `intelos policy status --format json` | Uses `$INTELOS_POLICY_KEYS` as the trusted keys |
| `GET /api/v1/route` | `intelos route --format json` | Query: `task`, `class`, `model`. Always 200; a refusal has `selected: null` and `refusal` |

`by_day` in the usage report, oldest first, one entry per UTC day that has gateway traffic:

```json
{"day": "2026-12-14", "requests": 41, "routed": 38, "refused": 3, "owned": 30, "usd": 0.0123}
```

`owned` counts routed requests that ran on owned hardware. `usd` excludes requests with unknown token usage.

Each request counts once in `requests`. `without_outcome` counts those with a recorded decision and no recorded outcome (also `outcome_unknown` in `by_decision`): sent or about to be sent, or still running ([THREAT_MODEL.md](THREAT_MODEL.md), "When the ledger fails"). They are in `requests` of `by_day`, but not in `routed`, `by_model`, `by_location` or the cost.

### Writes

| Method and path | Body | Same rules as |
|---|---|---|
| `POST /api/v1/deployments` | `{"alias": "orders", "model": "qwen-0.5b", "task": "order-extraction"}` (`task` optional only when the policy does not require evaluation) | `intelos deploy` |
| `POST /api/v1/deployments/{alias}/rollback` | Empty, `{}`, or `{"undo": 42}` | `intelos rollback [--undo SEQ]` |

`undo` is the `seq` of the deployment to undo, as the client last saw it. If another deployment is in force by now, the rollback is refused (409) and nothing changes. **Send it whenever a person decides:** without it, the deployment in force at that moment is undone, so of two people who each press "roll back" once, the second undoes the first one's rollback. Any other field, or an `undo` that is not a whole number, is a 400.

Responses:

```json
201 {"outcome": "recorded", "seq": 42, "title": "deploy orders → qwen-0.5b for order-extraction", "evaluation_seq": 17}
200 {"outcome": "unchanged", "message": "orders already serves qwen-0.5b"}
409 {"error": {"type": "refused", "message": "not deploying qwen-0.5b for order-extraction: …"}}
```

Refusal reasons come from the same checks as the CLI: unapproved policy, unknown model or task, failing, stale or inconclusive evaluation, fine-tune without a matching passing training run, no earlier model to roll back to, a deployment to undo that is no longer in force, or evidence that kept changing while it was checked (try again).

A rollback to a fine-tune that was deployed with a waiver repeats that waiver, with its reason and the name of the person who gave it, as long as the model's newest training run is still the one it was given for. After a later run, deploy it on the CLI and decide again.

These are **not** exposed: NeuralSurgeon waivers (`--waive`), `promote`, policy approval, model registration, training and evaluation. They stay operator actions on the CLI. Approving a policy in particular should stay a separate, deliberate step that can be signed with a key the API server never holds.
