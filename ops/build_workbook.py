"""Generate ops/workbook.json (an Azure Workbook gallery template) from the panels below.

Run `python3 ops/build_workbook.py` after editing; commit both files.
Deployed by infra/main.bicep (scripts/deploy-infra).
"""

import json
from pathlib import Path

EVENTS = """AppTraces
| where Message startswith "ddns_event "
| extend e = parse_json(substring(Message, 11))"""

# (title, visualization, query). Every query is scoped by the TimeRange parameter via timeContextFromParameter.
PANELS = [
    (
        "Requests by outcome",
        "barchart",
        f"""{EVENTS}
| summarize requests = count() by day = bin(TimeGenerated, {{TimeRange:grain}}), outcome = tostring(e.outcome)
| order by day asc""",
    ),
    (
        "Error rate (DNS updates that failed)",
        "timechart",
        f"""{EVENTS}
| where e.outcome in ("ok", "error")
| summarize error_pct = 100.0 * countif(e.outcome == "error") / count() by day = bin(TimeGenerated, {{TimeRange:grain}})
| order by day asc""",
    ),
    (
        "Real clients: requests by domain and action",
        "table",
        f"""{EVENTS}
| where e.outcome in ("ok", "error")
| summarize requests = count(), failed = countif(e.outcome == "error"), latest = max(TimeGenerated)
    by domain = tostring(e.domain), action = tostring(e.action)
| order by requests desc""",
    ),
    (
        "Latency (ms): p50 / p95 total, p95 DNS call",
        "timechart",
        f"""{EVENTS}
| where e.outcome in ("ok", "error")
| summarize p50_total = percentile(todouble(e.total_ms), 50), p95_total = percentile(todouble(e.total_ms), 95),
            p95_dns = percentile(todouble(e.dns_ms), 95) by day = bin(TimeGenerated, {{TimeRange:grain}})
| order by day asc""",
    ),
    (
        "Rejected requests: reason and sender",
        "table",
        f"""{EVENTS}
| where e.outcome == "rejected"
| summarize n = count(), latest = max(TimeGenerated)
    by reason = tostring(e.reason), user_agent = tostring(e.user_agent), xff = tostring(e.xff)
| order by n desc""",
    ),
    (
        "Failed DNS updates",
        "table",
        f"""{EVENTS}
| where e.outcome == "error"
| project TimeGenerated, domain = tostring(e.domain), action = tostring(e.action),
          version = tostring(e.version), correlation_id = tostring(e.correlation_id)
| order by TimeGenerated desc""",
    ),
    (
        "Platform requests (AppRequests, includes /api/health): count, failures, p95",
        "table",
        """AppRequests
| summarize requests = count(), failed = countif(Success == false), p95_ms = percentile(DurationMs, 95)
    by Name, ResultCode
| order by requests desc""",
    ),
]

TIME_RANGE = {
    "id": "time-range",
    "version": "KqlParameterItem/1.0",
    "name": "TimeRange",
    "label": "Time range",
    "type": 4,
    "isRequired": True,
    "value": {"durationMs": 604800000},
    "typeSettings": {
        "selectableValues": [
            {
                "durationMs": ms,
                "createdTime": "2020-01-01T00:00:00Z",
                "isInitialTime": False,
                "grain": 1,
                "useDashboardTimeRange": False,
            }
            for ms in (86400000, 259200000, 604800000, 2592000000)
        ],
        "allowCustom": True,
    },
}


def panel(i: int, title: str, viz: str, query: str) -> list[dict]:
    return [
        {"type": 1, "content": {"json": f"### {title}"}, "name": f"title-{i}"},
        {
            "type": 3,
            "content": {
                "version": "KqlItem/1.0",
                "query": query,
                "size": 1,
                "queryType": 0,
                "resourceType": "microsoft.operationalinsights/workspaces",
                "visualization": viz,
                "timeContextFromParameter": "TimeRange",
            },
            "name": f"query-{i}",
        },
    ]


items = [{"type": 9, "content": {"version": "KqlParameterItem/1.0", "parameters": [TIME_RANGE]}, "name": "parameters"}]
for i, p in enumerate(PANELS):
    items += panel(i, *p)

workbook = {
    "version": "Notebook/1.0",
    "items": items,
    "$schema": "https://github.com/Microsoft/Application-Insights-Workbooks/blob/master/schema/workbook.json",
}
Path(__file__).with_name("workbook.json").write_text(json.dumps(workbook, indent=2) + "\n")
