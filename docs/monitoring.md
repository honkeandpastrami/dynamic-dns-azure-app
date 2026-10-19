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

## Alerts

Defined in `ops/alerts.bicep`; apply with `scripts/deploy-alerts` (needs `az login`; `--what-if` previews). Emails go to `alerts@example.com` through action group `ddns-alerts` (the address must be verified once).

- **`ddns-server-error`:** fires when any `AppRequests` row has `Success == false` or a status >= 500, checked every 6 h over the last 6 h. Baseline over 30 days: 0, so a single event is abnormal. `Success` is true for a 400, so the status code is matched too.
- **Not alerted on:** 4xx (bad input), and exceptions (about 1 a day of `ConnectionAbortedException: The request stream was aborted` from the host's gRPC channel, so it would email daily).

**Gap:** nothing detects an app that does not answer. The 2026-10-18 incident (requests hung before reaching the app) would not trigger this alert. An external availability probe is needed for that. A standard availability test on `/api/health` was tried and Azure rejected the deployment (`Value cannot be null. Parameter name: format`) at frequencies 21600 and 3600 s, with and without content and SSL checks, and with the resource `kind` as `standard` or `ping`; cause not found.

Cost: log alert rules are billed per rule, cheapest at the longest interval. A 6 h query window can miss an error logged in the last minutes before the window closes (ingestion delay).
