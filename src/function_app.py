import ipaddress
import logging
import os
import uuid

import azure.functions as func

from dns.client import create_dns_client
from dns.handlers import build_response, get_client_ip, reject, update_dns_records
from dns.validators import validate_domain, validate_ip_address

RESOURCE_GROUP_NAME = os.environ.get("AZURE_RESOURCE_GROUP")
DNS_ZONE_NAME = os.environ.get("AZURE_DNS_ZONE")

app = func.FunctionApp()


@app.route(route="health", auth_level=func.AuthLevel.ANONYMOUS)
def health(req: func.HttpRequest) -> func.HttpResponse:
    return func.HttpResponse("OK", status_code=200)


@app.route(route="update")
def main(req: func.HttpRequest) -> func.HttpResponse:
    correlation_id = str(uuid.uuid4())
    logging.info(f"[{correlation_id}] Dynamic DNS update function processed a request.")

    if not all([RESOURCE_GROUP_NAME, DNS_ZONE_NAME]):
        return reject(req, correlation_id, 500, "config", "Configuration error: Missing required environment variables")

    record_set_name = req.params.get("domain")
    if not record_set_name:
        return reject(req, correlation_id, 400, "missing_domain", "Please pass 'domain' in the query string")

    if not validate_domain(record_set_name):
        return reject(req, correlation_id, 400, "invalid_domain", "Invalid domain")

    verbose = req.params.get("verbose", "false").lower() == "true"
    clear = req.params.get("clear", "false").lower() == "true"

    # Resolve IP address: explicit param takes precedence, then auto-detect from X-Forwarded-For.
    # Auto-detected IPs are routed to ipv4 or ipv6 based on address version.
    ip_address = None
    ipv6_address = (
        req.params.get("ipv6") or req.headers.get("X-Forwarded-For-IPv6") or req.headers.get("X-Real-IP-IPv6")
    )

    auto_ip = get_client_ip(req)
    if auto_ip and not clear:
        if not validate_ip_address(auto_ip):
            return reject(req, correlation_id, 400, "invalid_ip", f"Invalid IP address: {auto_ip}")
        if ipaddress.ip_address(auto_ip).version == 6:
            ipv6_address = ipv6_address or auto_ip
        else:
            ip_address = auto_ip

    if not clear and not ip_address and not ipv6_address:
        return reject(req, correlation_id, 400, "no_ip", "No IP address provided")

    if ipv6_address and not validate_ip_address(ipv6_address):
        return reject(req, correlation_id, 400, "invalid_ipv6", f"Invalid IPv6 address: {ipv6_address}")

    logging.info(f"[{correlation_id}] domain={record_set_name} ip={ip_address} ipv6={ipv6_address} clear={clear}")

    dns_client = create_dns_client()

    responses, failed = update_dns_records(
        dns_client, RESOURCE_GROUP_NAME, DNS_ZONE_NAME, record_set_name,
        ip_address, ipv6_address, clear, correlation_id
    )

    logging.info(f"[{correlation_id}] completed failed={failed}")

    return build_response(responses, verbose, failed)
