import pytest

from dns import telemetry


@pytest.fixture(autouse=True)
def no_event_defaults(monkeypatch):
    """function_app sets a version default at import; keep it out of tests that assert whole events."""
    monkeypatch.setattr(telemetry, "_defaults", {})
