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


def reasons(caplog):
    return [r.getMessage().split("reason=")[1].split()[0] for r in caplog.records if "rejected" in r.getMessage()]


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
