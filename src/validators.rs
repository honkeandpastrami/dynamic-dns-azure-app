use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Ignores surrounding whitespace; accepts and drops an IPv6 zone (`fe80::1%eth0`).
pub fn parse_ip(value: &str) -> Option<IpAddr> {
    let value = value.trim();
    if let Ok(ip) = value.parse::<Ipv4Addr>() {
        return Some(ip.into());
    }
    let address = match value.split_once('%') {
        Some((_, zone)) if zone.is_empty() || zone.contains('%') => return None,
        Some((address, _)) => address,
        None => value,
    };
    address.parse::<Ipv6Addr>().ok().map(IpAddr::from)
}

/// Dot-separated labels of letters, digits and single hyphens. Ignores surrounding whitespace.
pub fn is_valid_domain(domain: &str) -> bool {
    let domain = domain.trim();
    domain.len() <= 253 && !domain.contains("--") && domain.split('.').all(is_valid_label)
}

fn is_valid_label(label: &str) -> bool {
    (1..=63).contains(&label.len())
        && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !label.starts_with('-')
        && !label.ends_with('-')
}
