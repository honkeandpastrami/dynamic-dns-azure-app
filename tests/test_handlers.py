import json
from unittest.mock import MagicMock

from azure.core.exceptions import HttpResponseError, ResourceNotFoundError

from dns.handlers import build_response, get_client_ip, parse_forwarded_ip, reject, update_dns_records


class FakeReq:
    def __init__(self, params=None, headers=None):
        self.params = params or {}
        self.headers = headers or {}


class TestGetClientIp:
    def test_ip_from_param(self):
        req = FakeReq(params={"ip": "1.2.3.4"})
        assert get_client_ip(req) == "1.2.3.4"

    def test_ip_from_x_forwarded_for(self):
        req = FakeReq(params={}, headers={"X-Forwarded-For": "5.6.7.8, 10.0.0.1"})
        assert get_client_ip(req) == "5.6.7.8"

    def test_neither_present(self):
        req = FakeReq(params={}, headers={})
        assert get_client_ip(req) is None

    def test_empty_x_forwarded_for(self):
        req = FakeReq(params={}, headers={"X-Forwarded-For": ""})
        assert get_client_ip(req) is None

    def test_ipv6_in_header(self):
        req = FakeReq(params={}, headers={"X-Forwarded-For": "2001:db8::1"})
        assert get_client_ip(req) == "2001:db8::1"

    def test_param_takes_precedence_over_header(self):
        req = FakeReq(params={"ip": "1.2.3.4"}, headers={"X-Forwarded-For": "9.9.9.9"})
        assert get_client_ip(req) == "1.2.3.4"

    def test_ipv4_with_port_in_header(self):
        req = FakeReq(params={}, headers={"X-Forwarded-For": "203.0.113.7:51234"})
        assert get_client_ip(req) == "203.0.113.7"


class TestParseForwardedIp:
    def test_plain_ipv4(self):
        assert parse_forwarded_ip("1.2.3.4") == "1.2.3.4"

    def test_ipv4_with_port(self):
        assert parse_forwarded_ip("1.2.3.4:5678") == "1.2.3.4"

    def test_bare_ipv6_untouched(self):
        assert parse_forwarded_ip("2001:db8::1") == "2001:db8::1"

    def test_bracketed_ipv6_with_port(self):
        assert parse_forwarded_ip("[2001:db8::1]:5678") == "2001:db8::1"

    def test_bracketed_ipv6_without_port(self):
        assert parse_forwarded_ip("[2001:db8::1]") == "2001:db8::1"

    def test_first_hop_of_chain_with_port(self):
        assert parse_forwarded_ip("5.6.7.8:99, 10.0.0.1") == "5.6.7.8"

    def test_empty_and_degenerate(self):
        assert parse_forwarded_ip("") is None
        assert parse_forwarded_ip(" , 1.2.3.4") is None
        assert parse_forwarded_ip("[]") is None
        assert parse_forwarded_ip(":80") is None


def events(caplog):
    return [
        json.loads(r.getMessage().removeprefix("ddns_event ")) for r in caplog.records if "ddns_event" in r.getMessage()
    ]


class TestReject:
    def test_response_and_event(self, caplog):
        req = FakeReq(headers={"X-Forwarded-For": "1.2.3.4:55", "User-Agent": "inadyn/2.9"})
        with caplog.at_level("WARNING"):
            response = reject(req, "cid", 400, "no_ip", "No IP address provided")
        assert response.status_code == 400
        assert response.get_body() == b"No IP address provided"
        assert events(caplog) == [
            {
                "event": "update",
                "outcome": "rejected",
                "reason": "no_ip",
                "status": 400,
                "correlation_id": "cid",
                "xff": "1.2.3.4:55",
                "user_agent": "inadyn/2.9",
            }
        ]

    def test_server_errors_log_at_error_level(self, caplog):
        with caplog.at_level("WARNING"):
            reject(FakeReq(), "cid", 500, "config", "boom")
        assert caplog.records[0].levelname == "ERROR"

    def test_header_values_cannot_forge_log_lines(self, caplog):
        req = FakeReq(headers={"User-Agent": "x\n[evil] rejected"})
        with caplog.at_level("WARNING"):
            reject(req, "cid", 400, "no_ip", "m")
        assert "\n" not in caplog.records[0].getMessage()
        assert events(caplog)[0]["user_agent"] == "x\n[evil] rejected"

    def test_long_headers_are_truncated(self, caplog):
        req = FakeReq(headers={"X-Forwarded-For": "a" * 1000})
        with caplog.at_level("WARNING"):
            reject(req, "cid", 400, "no_ip", "m")
        assert len(events(caplog)[0]["xff"]) == 200


class TestUpdateDnsRecords:
    def test_update_ipv4_success(self):
        dns_client = MagicMock()
        responses, failed = update_dns_records(dns_client, "rg", "zone.com", "test", "1.2.3.4", None, False)
        assert not failed
        assert any("Updated A record" in r for r in responses)
        dns_client.record_sets.create_or_update.assert_called_once()
        args = dns_client.record_sets.create_or_update.call_args[0]
        assert args[:4] == ("rg", "zone.com", "test", "A")
        assert args[4].a_records[0].ipv4_address == "1.2.3.4"

    def test_update_ipv6_success(self):
        dns_client = MagicMock()
        responses, failed = update_dns_records(dns_client, "rg", "zone.com", "test", None, "2001:db8::1", False)
        assert not failed
        assert any("Updated AAAA record" in r for r in responses)

    def test_update_both_success(self):
        dns_client = MagicMock()
        responses, failed = update_dns_records(dns_client, "rg", "zone.com", "test", "1.2.3.4", "2001:db8::1", False)
        assert not failed
        assert dns_client.record_sets.create_or_update.call_count == 2

    def test_clear_only(self):
        dns_client = MagicMock()
        responses, failed = update_dns_records(dns_client, "rg", "zone.com", "test", None, None, True)
        assert not failed
        assert dns_client.record_sets.delete.call_count == 2
        dns_client.record_sets.create_or_update.assert_not_called()

    def test_clear_is_idempotent_when_not_found(self):
        dns_client = MagicMock()
        dns_client.record_sets.delete.side_effect = ResourceNotFoundError()
        responses, failed = update_dns_records(dns_client, "rg", "zone.com", "test", None, None, True)
        assert not failed
        assert any("No" in r and "to clear" in r for r in responses)

    def test_clear_does_not_recreate_records(self):
        dns_client = MagicMock()
        responses, failed = update_dns_records(dns_client, "rg", "zone.com", "test", "1.2.3.4", None, True)
        assert not failed
        dns_client.record_sets.delete.assert_called()
        dns_client.record_sets.create_or_update.assert_not_called()

    def test_http_response_error_returns_failed(self):
        dns_client = MagicMock()
        dns_client.record_sets.create_or_update.side_effect = HttpResponseError(message="Forbidden")
        responses, failed = update_dns_records(dns_client, "rg", "zone.com", "test", "1.2.3.4", None, False)
        assert failed
        assert any("Failed" in r for r in responses)

    def test_unexpected_exception_returns_failed(self):
        dns_client = MagicMock()
        dns_client.record_sets.create_or_update.side_effect = RuntimeError("boom")
        responses, failed = update_dns_records(dns_client, "rg", "zone.com", "test", "1.2.3.4", None, False)
        assert failed

    def test_ttl_is_300(self):
        dns_client = MagicMock()
        update_dns_records(dns_client, "rg", "zone.com", "test", "1.2.3.4", None, False)
        call_args = dns_client.record_sets.create_or_update.call_args
        record_set = call_args[0][4]
        assert record_set.ttl == 300


class TestBuildResponse:
    def test_success_non_verbose(self):
        response = build_response(["Updated A record for test to 1.2.3.4"], verbose=False, failed=False)
        assert response.status_code == 200
        assert response.get_body() == b"OK"

    def test_failure_non_verbose(self):
        response = build_response(["Failed to update DNS record"], verbose=False, failed=True)
        assert response.status_code == 500
        assert response.get_body() == b"KO"

    def test_success_verbose(self):
        response = build_response(["Updated A record for test to 1.2.3.4"], verbose=True, failed=False)
        assert response.status_code == 200
        body = response.get_body().decode()
        assert "Updated A record" in body
        assert "OK" in body

    def test_failure_verbose(self):
        response = build_response(["Failed to update DNS record"], verbose=True, failed=True)
        assert response.status_code == 500
        body = response.get_body().decode()
        assert "Failed" in body
        assert "KO" in body
