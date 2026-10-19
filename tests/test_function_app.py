import json
from unittest.mock import MagicMock

import azure.functions as func
import pytest

import function_app


def call(params=None, headers=None):
    req = func.HttpRequest(
        method="GET",
        url="/api/update",
        params=params or {},
        headers=headers or {},
        body=b"",
    )
    return function_app.main._function.get_user_function()(req)


@pytest.fixture(autouse=True)
def configured(monkeypatch):
    monkeypatch.setattr(function_app, "RESOURCE_GROUP_NAME", "rg")
    monkeypatch.setattr(function_app, "DNS_ZONE_NAME", "zone.com")


@pytest.fixture
def dns_client(monkeypatch):
    client = MagicMock()
    monkeypatch.setattr(function_app, "create_dns_client", lambda: client)
    return client


def events(caplog):
    return [
        json.loads(r.getMessage().removeprefix("ddns_event ")) for r in caplog.records if "ddns_event" in r.getMessage()
    ]


def reasons(caplog):
    return [e["reason"] for e in events(caplog) if e["outcome"] == "rejected"]


class TestRejections:
    @pytest.mark.parametrize(
        ("params", "headers", "status", "reason"),
        [
            ({}, {}, 400, "missing_domain"),
            ({"domain": "bad!domain", "ip": "1.2.3.4"}, {}, 400, "invalid_domain"),
            ({"domain": "home"}, {}, 400, "no_ip"),
            ({"domain": "home", "ip": "999.1.1.1"}, {}, 400, "invalid_ip"),
            ({"domain": "home"}, {"X-Forwarded-For": "garbage"}, 400, "invalid_ip"),
            ({"domain": "home", "ipv6": "nope"}, {}, 400, "invalid_ipv6"),
        ],
    )
    def test_each_rejection_is_logged_with_its_reason(self, caplog, params, headers, status, reason):
        with caplog.at_level("WARNING"):
            response = call(params, headers)
        assert response.status_code == status
        assert reasons(caplog) == [reason]

    def test_missing_config_is_logged(self, caplog, monkeypatch):
        monkeypatch.setattr(function_app, "DNS_ZONE_NAME", None)
        with caplog.at_level("WARNING"):
            response = call({"domain": "home", "ip": "1.2.3.4"})
        assert response.status_code == 500
        assert reasons(caplog) == ["config"]


class TestEventVersion:
    def test_events_carry_the_stamped_version(self, monkeypatch, tmp_path, caplog):
        stamp = tmp_path / "build.json"
        stamp.write_text('{"version": "1.2.3"}')
        monkeypatch.setattr(function_app, "BUILD_INFO_PATH", stamp)
        function_app.configure_telemetry()
        with caplog.at_level("WARNING"):
            call({})
        assert events(caplog)[0]["version"] == "1.2.3"

    def test_unstamped_build_reports_dev(self, monkeypatch, tmp_path, caplog):
        monkeypatch.setattr(function_app, "BUILD_INFO_PATH", tmp_path / "missing.json")
        function_app.configure_telemetry()
        with caplog.at_level("WARNING"):
            call({})
        assert events(caplog)[0]["version"] == "dev"


class TestUpdate:
    def test_ip_from_forwarded_header_with_port(self, dns_client):
        response = call({"domain": "home"}, {"X-Forwarded-For": "203.0.113.7:51234"})
        assert response.status_code == 200
        args = dns_client.record_sets.create_or_update.call_args[0]
        assert args[2:4] == ("home", "A")
        assert args[4]["arecords"] == [{"ipv4_address": "203.0.113.7"}]

    def test_explicit_ip_wins_over_header(self, dns_client):
        call({"domain": "home", "ip": "1.2.3.4"}, {"X-Forwarded-For": "9.9.9.9:1"})
        args = dns_client.record_sets.create_or_update.call_args[0]
        assert args[4]["arecords"] == [{"ipv4_address": "1.2.3.4"}]

    def test_whitespace_around_ip_is_tolerated(self, dns_client):
        assert call({"domain": "home", "ip": " 1.2.3.4 "}).status_code == 200

    def test_ip_junk_is_ignored_when_clearing(self, dns_client):
        response = call({"domain": "home", "clear": "true"}, {"X-Forwarded-For": "garbage"})
        assert response.status_code == 200
        dns_client.record_sets.delete.assert_called()


class TestUpdateEvent:
    def test_success_event(self, dns_client, caplog):
        with caplog.at_level("INFO"):
            call({"domain": "home", "ip": "1.2.3.4", "ipv6": "2001:db8::1"})
        (event,) = events(caplog)
        assert event["outcome"] == "ok"
        assert event["status"] == 200
        assert event["domain"] == "home"
        assert event["action"] == "update"
        assert event["ip_family"] == "v4+v6"
        assert {"dns_ms", "total_ms", "correlation_id"} <= event.keys()

    def test_clear_event_has_no_ip_family(self, dns_client, caplog):
        with caplog.at_level("INFO"):
            call({"domain": "home", "clear": "true"})
        (event,) = events(caplog)
        assert event["action"] == "clear"
        assert event["ip_family"] is None

    def test_dns_failure_event(self, dns_client, caplog):
        dns_client.record_sets.create_or_update.side_effect = RuntimeError("boom")
        with caplog.at_level("INFO"):
            response = call({"domain": "home", "ip": "1.2.3.4"})
        assert response.status_code == 500
        assert events(caplog)[-1]["outcome"] == "error"

    def test_client_creation_failure_returns_ko(self, monkeypatch, caplog):
        def boom():
            raise RuntimeError("no credential")

        monkeypatch.setattr(function_app, "create_dns_client", boom)
        with caplog.at_level("INFO"):
            response = call({"domain": "home", "ip": "1.2.3.4"})
        assert response.status_code == 500
        assert response.get_body() == b"KO"
        assert events(caplog)[-1]["outcome"] == "error"


class TestHealth:
    def call_health(self):
        req = func.HttpRequest(method="GET", url="/api/health", params={}, headers={}, body=b"")
        return function_app.health._function.get_user_function()(req)

    def test_reports_status_and_python(self, monkeypatch, tmp_path):
        monkeypatch.setattr(function_app, "BUILD_INFO_PATH", tmp_path / "missing.json")
        response = self.call_health()
        body = json.loads(response.get_body())
        assert response.status_code == 200
        assert body["status"] == "OK"
        assert body["commit"] == "dev"
        assert body["version"] == "dev"
        assert body["python"].startswith("3.")

    def test_reports_stamped_version_and_commit(self, monkeypatch, tmp_path):
        stamp = tmp_path / "build.json"
        stamp.write_text('{"version": "1.2.3", "commit": "abc1234"}')
        monkeypatch.setattr(function_app, "BUILD_INFO_PATH", stamp)
        body = json.loads(self.call_health().get_body())
        assert body["version"] == "1.2.3"
        assert body["commit"] == "abc1234"

    def test_ignores_corrupt_build_info(self, monkeypatch, tmp_path):
        stamp = tmp_path / "build.json"
        stamp.write_text("not json")
        monkeypatch.setattr(function_app, "BUILD_INFO_PATH", stamp)
        body = json.loads(self.call_health().get_body())
        assert body["commit"] == "dev"
        assert body["version"] == "dev"


class TestReady:
    def call_ready(self):
        req = func.HttpRequest(method="GET", url="/api/ready", params={}, headers={}, body=b"")
        return function_app.ready._function.get_user_function()(req)

    def test_ready_when_zone_is_readable(self, dns_client):
        response = self.call_ready()
        assert response.status_code == 200
        dns_client.zones.get.assert_called_once_with("rg", "zone.com")

    def test_not_ready_when_access_fails(self, dns_client):
        dns_client.zones.get.side_effect = RuntimeError("forbidden")
        response = self.call_ready()
        assert response.status_code == 503
        assert json.loads(response.get_body())["reason"] == "dns_access"

    def test_not_ready_without_config(self, monkeypatch):
        monkeypatch.setattr(function_app, "DNS_ZONE_NAME", None)
        assert self.call_ready().status_code == 500
