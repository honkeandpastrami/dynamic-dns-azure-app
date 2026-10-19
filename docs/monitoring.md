# Monitoring

## Data

- `ddns_event {json}` traces (`AppTraces`): one per `/api/update` call, with `outcome` (`ok` | `error` | `rejected`), `status`, `reason`, `domain`, `action`, `total_ms`, `dns_ms`, `version`.
- `AppRequests`: every HTTP invocation the host served, including `/api/health` (needs `Host.Results` = `Information` in `host.json`). Requests that never reach the host are not here; see the [instance cap incident](incident-2026-10-18-instance-cap.md).

## Workbook

Panels: requests by outcome, error rate, requests by domain/action (real clients), p50/p95 latency, rejection reasons and senders, failed updates, platform requests. A time-range parameter drives all of them.

- Source: `ops/build_workbook.py` generates `ops/workbook.json`. Edit the script, run `python3 ops/build_workbook.py`, commit both (CI fails if they differ).
- Deploy (create or update, idempotent): `scripts/deploy-workbook` (needs `az login`). It prints the portal link.
- Every query was run against the workspace before deploying. The rendered layout was not checked in the portal by the author.

## Ad-hoc queries

`ops/queries.kql` has the same queries for the Log Analytics query editor. KQL reserves some words as names (`last`, for one): use `latest`.
