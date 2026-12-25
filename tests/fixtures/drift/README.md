# Engine output with an unknown schema version

Used by `tests/integration_inventory.rs`. `*.v1.json` and `report.known.json`
are output of the engine revisions in
[`platform/integration-inventory-v2.json`](../../../platform/integration-inventory-v2.json),
made on 2026-12-25 (machine paths and the user name were rewritten, and the
Sandbox evidence keeps one of its sessions). Each `*.unknown.json` is such a
document in which only the version was changed, to one that does not exist.

Two are made differently:

- `neuralsurgeon/run/` is hand-written.
- `chronos/envelope.unknown.json` and `constellation/export.unknown.json` start
  from files those projects committed. The Constellation export is cut to one
  entry per calibration list.
