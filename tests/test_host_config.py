import json
from pathlib import Path

HOST_JSON = Path(__file__).parent.parent / "src" / "host.json"


def test_host_results_is_information():
    # Host.Results feeds the App Insights `requests` table. Any level above Information
    # drops successful requests (a hang at the instance cap).
    levels = json.loads(HOST_JSON.read_text())["logging"]["logLevel"]
    assert levels["Host.Results"] == "Information"
