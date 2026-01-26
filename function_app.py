import ipaddress
import logging
import os
import re

import azure.functions as func
from azure.core.exceptions import HttpResponseError, ResourceNotFoundError
from azure.identity import DefaultAzureCredential
from azure.mgmt.dns import DnsManagementClient
from azure.mgmt.resource import SubscriptionClient

# Get configuration from environment variables
RESOURCE_GROUP_NAME = os.environ.get("AZURE_RESOURCE_GROUP")
DNS_ZONE_NAME = os.environ.get("AZURE_DNS_ZONE")


app = func.FunctionApp()


def validate_ip_address(ip_str):
    """Validate if the provided string is a valid IP address."""
    if not ip_str or not isinstance(ip_str, str):
        return False
    try:
        ipaddress.ip_address(ip_str.strip())
        return True
    except ValueError:
        return False


def validate_domain(domain):
    """Validate if the provided string is a valid domain name."""
    if not domain or not isinstance(domain, str):
        return False

    domain = domain.strip()

    # Basic domain validation regex
    # Allows: letters, numbers, hyphens, dots
    # Must start and end with alphanumeric
    # No consecutive dots or hyphens
    pattern = r"^[a-zA-Z0-9]([a-zA-Z0-9\-]{0,61}[a-zA-Z0-9])?(\.[a-zA-Z0-9]([a-zA-Z0-9\-]{0,61}[a-zA-Z0-9])?)*$"

    if not re.match(pattern, domain):
        return False

    # Additional checks
    if len(domain) > 253:  # RFC 1035 limit
        return False

    if domain.startswith(".") or domain.endswith("."):
        return False

    # Check for consecutive dots or hyphens
    if ".." in domain or "--" in domain:
        return False

    return True


def get_subscription_id(credential: DefaultAzureCredential) -> str:
    """
    Returns the first subscription the identity can read.
    In single-subscription setups this is always correct.
    """

    sub_client = SubscriptionClient(credential)
    subs = list(sub_client.subscriptions.list())
    if not subs:
        raise RuntimeError("No subscriptions found for this identity.")
    return subs[0].subscription_id


@app.route(route="<function-app>")
def main(req: func.HttpRequest) -> func.HttpResponse:
    logging.info("Dynamic DNS update function processed a request.")

    # Validate environment variables
    if not all([RESOURCE_GROUP_NAME, DNS_ZONE_NAME]):
        logging.error("Missing required environment variables")
        return func.HttpResponse("Configuration error: Missing required environment variables", status_code=500)

    # Get required parameters (DuckDNS-style interface)
    _record_set_name = req.params.get("domain")  # DuckDNS uses 'domains' (plural)

    # Validate required parameters
    if not _record_set_name:
        return func.HttpResponse("Please pass 'domain' in the query string", status_code=400)

    if not validate_domain(_record_set_name):
        return func.HttpResponse("Invalid domain", status_code=400)

    # Get optional parameters
    _ip_address = (
        req.params.get("ip") or req.headers.get("X-Forwarded-For", req.get_body().decode()).split(",")[0].strip()
    )
    _ipv6_address = (
        req.params.get("ipv6") or req.headers.get("X-Forwarded-For-IPv6") or req.headers.get("X-Real-IP-IPv6")
    )
    _verbose = req.params.get("verbose", "false").lower() == "true"
    _clear = req.params.get("clear", "false").lower() == "true"

    # Ensure we have a valid IP address for updates
    if not _ip_address:
        return func.HttpResponse("No IP address provided", status_code=400)

    # Validate IPv4 address if provided or obtained from request
    if _ip_address and not validate_ip_address(_ip_address):
        return func.HttpResponse(f"Invalid IPv4 address: {_ip_address}", status_code=400)

    # Validate IPv6 address if provided or obtained from request
    if _ipv6_address and not validate_ip_address(_ipv6_address):
        return func.HttpResponse(f"Invalid IPv6 address: {_ipv6_address}", status_code=400)

    # Authenticate and create DNS management client
    credential = DefaultAzureCredential()
    subscription_id = get_subscription_id(credential)
    dns_client = DnsManagementClient(credential, subscription_id)

    # Process each domain (DuckDNS-style)
    responses = []
    failed = False

    try:
        # Clear the record if specified
        if _clear:
            dns_client.record_sets.delete(RESOURCE_GROUP_NAME, DNS_ZONE_NAME, _record_set_name, "A")
            dns_client.record_sets.delete(RESOURCE_GROUP_NAME, DNS_ZONE_NAME, _record_set_name, "AAAA")
            responses.append(f"Cleared DNS record for {_record_set_name}")

        # Update the DNS record with the provided IP address
        if _ip_address:
            _record_set = {"ttl": 3600, "arecords": [{"ipv4_address": _ip_address}]}
            dns_client.record_sets.create_or_update(
                RESOURCE_GROUP_NAME, DNS_ZONE_NAME, _record_set_name, "A", _record_set
            )
            responses.append(f"Updated DNS record for {_record_set_name} to {_ip_address}")

        # Handle IPv6 record update if provided
        if _ipv6_address:
            _record_set = {"ttl": 3600, "aaaa_records": [{"ipv6_address": _ipv6_address}]}
            dns_client.record_sets.create_or_update(
                RESOURCE_GROUP_NAME, DNS_ZONE_NAME, _record_set_name, "AAAA", _record_set
            )
            responses.append(f"Updated IPv6 record for {_record_set_name} to {_ipv6_address}")

    except ResourceNotFoundError:
        logging.warning(f"DNS record not found: {_record_set_name}")
        responses.append(f"DNS record not found: {_record_set_name}")
        failed = True
    except HttpResponseError as e:
        logging.error(f"Azure API error for {_record_set_name}: {e.message}")
        responses.append("Failed to update DNS record")
        failed = True
    except Exception as e:
        logging.exception(f"Unexpected error updating {_record_set_name}")
        responses.append("An unexpected error occurred")
        failed = True

    responses.append("OK" if not failed else "KO")

    # Verbose output if requested
    if _verbose:
        return func.HttpResponse("\n".join(responses), status_code=200 if not failed else 400)

    return func.HttpResponse(responses[-1], status_code=200 if not failed else 400)
