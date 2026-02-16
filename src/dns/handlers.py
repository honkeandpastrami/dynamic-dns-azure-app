import logging

import azure.functions as func
from azure.core.exceptions import HttpResponseError, ResourceNotFoundError


def get_client_ip(req):
    return req.params.get("ip") or req.headers.get("X-Forwarded-For", "").split(",")[0].strip() or None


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
