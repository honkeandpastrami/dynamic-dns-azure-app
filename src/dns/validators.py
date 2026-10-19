import ipaddress
import re


def validate_ip_address(ip_str: str | None) -> bool:
    if not ip_str or not isinstance(ip_str, str):
        return False
    try:
        ipaddress.ip_address(ip_str.strip())
        return True
    except ValueError:
        return False


def validate_domain(domain: str | None) -> bool:
    if not domain or not isinstance(domain, str):
        return False

    domain = domain.strip()

    pattern = r"^[a-zA-Z0-9]([a-zA-Z0-9\-]{0,61}[a-zA-Z0-9])?(\.[a-zA-Z0-9]([a-zA-Z0-9\-]{0,61}[a-zA-Z0-9])?)*$"

    if not re.match(pattern, domain):
        return False

    if len(domain) > 253:
        return False

    if domain.startswith(".") or domain.endswith("."):
        return False

    return ".." not in domain and "--" not in domain
