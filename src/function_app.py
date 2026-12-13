import ipaddress
import json
import logging
import os
import platform
import time
import uuid
from pathlib import Path
from typing import Any

import azure.functions as func

from dns.client import create_dns_client
from dns.handlers import build_response, get_client_ip, reject, update_dns_records
from dns.telemetry import log_event, set_defaults
from dns.validators import validate_domain, validate_ip_address

RESOURCE_GROUP_NAME = os.environ.get("AZURE_RESOURCE_GROUP")
DNS_ZONE_NAME = os.environ.get("AZURE_DNS_ZONE")

BUILD_INFO_PATH = Path(__file__).parent / "build.json"

app = func.FunctionApp()


def load_build_info() -> dict[str, Any]:
    """Version and commit stamped into build.json at release time; absent in local dev."""
    try:
        return json.loads(BUILD_INFO_PATH.read_text())
    except (OSError, ValueError):
        return {}


def configure_telemetry() -> None:
    set_defaults(version=load_build_info().get("version", "dev"))


configure_telemetry()


def json_response(body: dict[str, Any], status_code: int = 200) -> func.HttpResponse:
    return func.HttpResponse(json.dumps(body), status_code=status_code, mimetype="application/json")


@app.route(route="health", auth_level=func.AuthLevel.ANONYMOUS)
def health(req: func.HttpRequest) -> func.HttpResponse:
    info = load_build_info()
    return json_response(
        {
            "status": "OK",
            "version": info.get("version", "dev"),
            "commit": info.get("commit", "dev"),
            "python": platform.python_version(),
        },
    )


@app.route(route="ready")
def ready(req: func.HttpRequest) -> func.HttpResponse:
    """Authenticated deep check: proves the managed identity can read the DNS zone."""
    if not RESOURCE_GROUP_NAME or not DNS_ZONE_NAME:
        return json_response({"status": "KO", "reason": "config"}, 500)
    try:
        create_dns_client().zones.get(RESOURCE_GROUP_NAME, DNS_ZONE_NAME)
    except Exception:
        logging.exception("Readiness check failed")
        return json_response({"status": "KO", "reason": "dns_access"}, 503)
    return json_response({"status": "OK", "zone": DNS_ZONE_NAME})


@app.route(route="update")
def main(req: func.HttpRequest) -> func.HttpResponse:
    started = time.perf_counter()
    correlation_id = str(uuid.uuid4())
    logging.info(f"[{correlation_id}] Dynamic DNS update function processed a request.")

    if not RESOURCE_GROUP_NAME or not DNS_ZONE_NAME:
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

    dns_started = time.perf_counter()
    try:
        dns_client = create_dns_client()
    except Exception:
        logging.exception(f"[{correlation_id}] Could not create DNS client")
        responses, failed = ["An unexpected error occurred"], True
    else:
        responses, failed = update_dns_records(
            dns_client,
            RESOURCE_GROUP_NAME,
            DNS_ZONE_NAME,
            record_set_name,
            ip_address,
            ipv6_address,
            clear,
            correlation_id,
        )
    dns_ms = round((time.perf_counter() - dns_started) * 1000)

    response = build_response(responses, verbose, failed)
    log_event(
        logging.ERROR if failed else logging.INFO,
        event="update",
        outcome="error" if failed else "ok",
        status=response.status_code,
        correlation_id=correlation_id,
        domain=record_set_name,
        action="clear" if clear else "update",
        ip_family="+".join(f for f, v in (("v4", ip_address), ("v6", ipv6_address)) if v and not clear) or None,
        dns_ms=dns_ms,
        total_ms=round((time.perf_counter() - started) * 1000),
    )
    return response
