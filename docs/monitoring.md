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

| Alert | Fires when | Why this shape |
|---|---|---|
| `ddns-health-down` | `/api/health` fails (not 200 with `"status": "OK"`, or no answer in 30 s) from at least 2 of 3 US locations (West, Central, East) within 12 h. Probe every 6 h; each location retries 3 times before reporting a failure. | The incident was requests that hang and never reach the app, so no log alert can see it. One home router is the only client, so probing from the US is enough. |
| `ddns-server-error` | Any `AppRequests` row with `Success == false` or status >= 500, checked every 6 h. | Baseline over 30 days: 0. A single event is abnormal because traffic is sparse. `Success` is true for a 400, so the status code is matched too. |

Deliberately not alerted: 4xx (bad input), and exceptions (about 1 a day of `ConnectionAbortedException: The request stream was aborted` from the host's gRPC channel, so it would email daily).

Cost: the probe is billed per execution. A third-party figure is $0.0005 per run, so 3 locations x 4 runs a day is under $1 a month. Log alert rules are billed per rule, cheapest at the longest interval.

Known limits: a 6 h interval means up to 6 h to notice an outage. A 6 h query window can miss an error logged in the last minutes before the window closes (ingestion delay).
