# Monitoring

## Data

- `ddns_event {json}` traces (`AppTraces`): one per `/api/update` call, with `outcome` (`ok` | `error` | `rejected`), `status`, `reason`, `domain`, `action`, `total_ms`, `dns_ms`, `version`. All of the app's own lines are logged at `Information`, failures included: filter by content, not by severity.
- `AppRequests`: every HTTP invocation the host served, including `/api/health` (needs `Host.Results` = `Information` in `host.json`). Requests that never reach the host (for example, beyond the instance cap) are not here.

## Workbook

Panels: requests by outcome, error rate, requests by domain/action (real clients), p50/p95 latency, rejection reasons and senders, failed updates, platform requests. A time-range parameter drives all of them.

- Source: `ops/build_workbook.py` generates `ops/workbook.json`. Edit the script, run `python3 ops/build_workbook.py`, commit both (CI fails if they differ).
- Deployed with the rest of the infrastructure by `scripts/deploy-infra` ([infrastructure.md](infrastructure.md)).
- Every query was run against the workspace before deploying. The rendered layout was not checked in the portal by the author.

## Ad-hoc queries

`ops/queries.kql` has the same queries for the Log Analytics query editor. KQL reserves some words as names (`last`, for one): use `latest`.

## Alerts

Defined in `ops/alerts.bicep`, deployed by `scripts/deploy-infra`. Emails go to the `alertEmail` parameter through action group `ddns-alerts` (the address must be verified once). `ddns` in the names below is the `alertNamePrefix` parameter.

- **`ddns-server-error`:** fires when any `AppRequests` row has `Success == false` or a status >= 500, checked every 6 h over the last 6 h. Baseline over 30 days: 0, so a single event is abnormal. `Success` is true for a 400, so the status code is matched too.
- **`ddns-health-down`:** a standard availability test (`ddns-health`) does `GET /api/health` every 15 min from San Jose, Miami and Ashburn, expecting 200. The alert fires, with severity 1, when at least 2 of the 3 locations fail; it is evaluated hourly over 12 h. This is what catches a hang at the instance cap, which never reaches the app and so never logs a 5xx.
- **Not alerted on:** 4xx (bad input), and exceptions (the Python app had about 1 a day from the host's gRPC channel to it, which the Rust app doesn't use; its own rate isn't known yet).

Cost: log alert rules are billed per rule, cheapest at the longest interval. A 6 h query window can miss an error logged in the last minutes before the window closes (ingestion delay).
