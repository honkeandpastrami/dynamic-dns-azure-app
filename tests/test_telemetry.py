import json
import logging

from dns import telemetry


def test_events_carry_the_defaults(caplog, monkeypatch):
    monkeypatch.setattr(telemetry, "_defaults", {})
    telemetry.set_defaults(version="1.2.3")
    with caplog.at_level(logging.INFO):
        telemetry.log_event(logging.INFO, event="update", outcome="ok")
    event = json.loads(caplog.messages[0].removeprefix("ddns_event "))
    assert event == {"event": "update", "outcome": "ok", "version": "1.2.3"}


def test_event_fields_override_defaults(caplog, monkeypatch):
    monkeypatch.setattr(telemetry, "_defaults", {"version": "1.2.3"})
    with caplog.at_level(logging.INFO):
        telemetry.log_event(logging.INFO, version="other")
    assert json.loads(caplog.messages[0].removeprefix("ddns_event "))["version"] == "other"
