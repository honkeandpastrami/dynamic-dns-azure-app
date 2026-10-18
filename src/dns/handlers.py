import logging

import azure.functions as func
from azure.core.exceptions import HttpResponseError, ResourceNotFoundError

from dns.telemetry import log_event


def parse_forwarded_ip(value):
    """Return the first hop of an X-Forwarded-For value, without any port suffix.

    Azure front ends may send "1.2.3.4:51234" or "[2001:db8::1]:51234"; bare IPv6 is left untouched.
    """
    hop = value.split(",")[0].strip()
    if hop.startswith("["):
        return hop[1:].split("]")[0] or None
    if hop.count(":") == 1:
        return hop.split(":")[0] or None
    return hop or None


def get_client_ip(req):
    return (req.params.get("ip") or "").strip() or parse_forwarded_ip(req.headers.get("X-Forwarded-For", "")) or None


def reject(req, correlation_id, status_code, reason, message):
    """Log why a request was refused (with the headers needed to diagnose it) and build the response."""
    log_event(
        logging.ERROR if status_code >= 500 else logging.WARNING,
        event="update",
        outcome="rejected",
        reason=reason,
        status=status_code,
        correlation_id=correlation_id,
        xff=req.headers.get("X-Forwarded-For", "")[:200],
        user_agent=req.headers.get("User-Agent", "")[:200],
    )
    return func.HttpResponse(message, status_code=status_code)


def update_dns_records(
    dns_client, resource_group, dns_zone, record_set_name, ip_address, ipv6_address, clear, correlation_id=None
):
    responses = []
    failed = False
    prefix = f"[{correlation_id}] " if correlation_id else ""

    try:
        if clear:
            for record_type in ("A", "AAAA"):
                try:
                    dns_client.record_sets.delete(resource_group, dns_zone, record_set_name, record_type)
                    responses.append(f"Cleared {record_type} record for {record_set_name}")
                except ResourceNotFoundError:
                    logging.info(f"{prefix}No {record_type} record found for {record_set_name}, skipping")
                    responses.append(f"No {record_type} record to clear for {record_set_name}")
        else:
            if ip_address:
                record_set = {"ttl": 300, "arecords": [{"ipv4_address": ip_address}]}
                dns_client.record_sets.create_or_update(resource_group, dns_zone, record_set_name, "A", record_set)
                responses.append(f"Updated A record for {record_set_name} to {ip_address}")

            if ipv6_address:
                record_set = {"ttl": 300, "aaaa_records": [{"ipv6_address": ipv6_address}]}
                dns_client.record_sets.create_or_update(resource_group, dns_zone, record_set_name, "AAAA", record_set)
                responses.append(f"Updated AAAA record for {record_set_name} to {ipv6_address}")

    except HttpResponseError as e:
        logging.error(f"{prefix}Azure API error for {record_set_name}: {e.message}")
        responses.append("Failed to update DNS record")
        failed = True
    except Exception:
        logging.exception(f"{prefix}Unexpected error updating {record_set_name}")
        responses.append("An unexpected error occurred")
        failed = True

    return responses, failed


def build_response(responses, verbose, failed):
    responses.append("OK" if not failed else "KO")
    status_code = 200 if not failed else 500
    if verbose:
        return func.HttpResponse("\n".join(responses), status_code=status_code)
    return func.HttpResponse(responses[-1], status_code=status_code)
