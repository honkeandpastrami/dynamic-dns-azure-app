import json
from pathlib import Path

HOST_JSON = Path(__file__).parent.parent / "src" / "host.json"


def test_host_results_is_information():
    # Host.Results feeds the App Insights `requests` table. Any level above Information
    # drops successful requests (docs/incident-2026-10-18-instance-cap.md, issue #14).
    levels = json.loads(HOST_JSON.read_text())["logging"]["logLevel"]
    assert levels["Host.Results"] == "Information"
