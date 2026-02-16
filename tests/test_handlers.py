from unittest.mock import MagicMock, patch

import pytest
from azure.core.exceptions import HttpResponseError, ResourceNotFoundError

from dns.handlers import build_response, get_client_ip, update_dns_records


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


class TestUpdateDnsRecords:
    def test_update_ipv4_success(self):
        dns_client = MagicMock()
        responses, failed = update_dns_records(
            dns_client, "rg", "zone.com", "test", "1.2.3.4", None, False
        )
        assert not failed
        assert any("Updated A record" in r for r in responses)
        dns_client.record_sets.create_or_update.assert_called_once_with(
            "rg", "zone.com", "test", "A", {"ttl": 300, "arecords": [{"ipv4_address": "1.2.3.4"}]}
        )

    def test_update_ipv6_success(self):
        dns_client = MagicMock()
        responses, failed = update_dns_records(
            dns_client, "rg", "zone.com", "test", None, "2001:db8::1", False
        )
        assert not failed
        assert any("Updated AAAA record" in r for r in responses)

    def test_update_both_success(self):
        dns_client = MagicMock()
        responses, failed = update_dns_records(
            dns_client, "rg", "zone.com", "test", "1.2.3.4", "2001:db8::1", False
        )
        assert not failed
        assert dns_client.record_sets.create_or_update.call_count == 2

    def test_clear_only(self):
        dns_client = MagicMock()
        responses, failed = update_dns_records(
            dns_client, "rg", "zone.com", "test", None, None, True
        )
        assert not failed
        assert dns_client.record_sets.delete.call_count == 2
        dns_client.record_sets.create_or_update.assert_not_called()

    def test_clear_is_idempotent_when_not_found(self):
        dns_client = MagicMock()
        dns_client.record_sets.delete.side_effect = ResourceNotFoundError()
        responses, failed = update_dns_records(
            dns_client, "rg", "zone.com", "test", None, None, True
        )
        assert not failed
        assert any("No" in r and "to clear" in r for r in responses)

    def test_clear_does_not_recreate_records(self):
        dns_client = MagicMock()
        responses, failed = update_dns_records(
            dns_client, "rg", "zone.com", "test", "1.2.3.4", None, True
        )
        assert not failed
        dns_client.record_sets.delete.assert_called()
        dns_client.record_sets.create_or_update.assert_not_called()

    def test_http_response_error_returns_failed(self):
        dns_client = MagicMock()
        dns_client.record_sets.create_or_update.side_effect = HttpResponseError(message="Forbidden")
        responses, failed = update_dns_records(
            dns_client, "rg", "zone.com", "test", "1.2.3.4", None, False
        )
        assert failed
        assert any("Failed" in r for r in responses)

    def test_unexpected_exception_returns_failed(self):
        dns_client = MagicMock()
        dns_client.record_sets.create_or_update.side_effect = RuntimeError("boom")
        responses, failed = update_dns_records(
            dns_client, "rg", "zone.com", "test", "1.2.3.4", None, False
        )
        assert failed

    def test_ttl_is_300(self):
        dns_client = MagicMock()
        update_dns_records(dns_client, "rg", "zone.com", "test", "1.2.3.4", None, False)
        call_args = dns_client.record_sets.create_or_update.call_args
        record_set = call_args[0][4]
        assert record_set["ttl"] == 300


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
