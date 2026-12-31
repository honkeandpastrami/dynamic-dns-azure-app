# Monitoring

## Data

- `ddns_event {json}` traces (`AppTraces`): one per `/api/update` call, with `outcome` (`ok` | `error` | `rejected`), `status`, `reason`, `domain`, `action`, `total_ms`, `dns_ms`, `version`. Severity is always `Information`: filter on `outcome`.
- `AppRequests`: every HTTP invocation the host served, including `/api/health` (needs `Host.Results` = `Information` in `host.json`). Requests that never reach the host (for example, beyond the instance cap) are not here.

## Workbook

Panels: requests by outcome, error rate, requests by domain/action (real clients), p50/p95 latency, rejection reasons and senders, failed updates, platform requests. A time-range parameter drives all of them.

- To change a panel, edit `ops/build_workbook.py`.
- `scripts/deploy-infra` generates the workbook from it and deploys it with the rest of the infrastructure ([infrastructure.md](infrastructure.md)).
- Every query was run against the workspace before deploying. The rendered layout was not checked in the portal by the author.

## Ad-hoc queries

`ops/queries.kql` has the same queries for the Log Analytics query editor. KQL reserves some words as names (`last`, for one): use `latest`.

## Alerts

Defined in `ops/alerts.bicep`, deployed by `scripts/deploy-infra`. Emails go to the `alertEmail` parameter through action group `ddns-alerts` (the address must be verified once). The `ddns` prefix of the names is `alertNamePrefix`.

- **`ddns-server-error`:** fires when any `AppRequests` row has `Success == false` or a status >= 500, checked every 6 h over the last 6 h. Baseline over 30 days: 0, so a single event is abnormal. `Success` is true for a 400, so the status code is matched too.
- **`ddns-health-down`:** a standard availability test (`ddns-health`) does `GET /api/health` every 15 min from San Jose and Ashburn, expecting 200. The alert fires, with severity 1, when both locations fail; it is evaluated hourly over 12 h. This is what catches a hang at the instance cap, which never reaches the app and so never logs a 5xx.
- **Not alerted on:** 4xx (bad input), and exceptions that don't fail a request.

Cost: the availability test is billed per run from each location, and 15 min is the longest interval Azure allows. Log alert rules are billed per rule, cheapest at the longest interval. A 6 h query window can miss an error logged in the last minutes before the window closes (ingestion delay).
