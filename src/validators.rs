use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Parse an IP address, ignoring surrounding whitespace. An IPv6 zone (`fe80::1%eth0`) is allowed and dropped.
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

/// Whether `domain` (ignoring surrounding whitespace) is a record set name the app accepts: dot-separated labels of
/// letters, digits and single hyphens.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_ip_addresses() {
        for ip in [
            "192.168.1.1",
            "1.2.3.4",
            "2001:db8::1",
            "2001:0db8:0000:0000:0000:0000:0000:0001",
            "::ffff:1.2.3.4",
            "fe80::1%eth0",
            "  1.2.3.4  ",
        ] {
            assert!(parse_ip(ip).is_some(), "{ip}");
        }
    }

    #[test]
    fn rejects_other_strings_as_ip() {
        for ip in [
            "",
            " ",
            "not-an-ip",
            "192.168.1",
            "999.1.1.1",
            "01.2.3.4",
            "1.2.3.4:80",
            "[2001:db8::1]",
            "2001:db8::1/64",
            "fe80::1%",
            "1.2.3.4%eth0",
        ] {
            assert!(parse_ip(ip).is_none(), "{ip}");
        }
    }

    #[test]
    fn accepts_domains() {
        let label = "a".repeat(63);
        for domain in [
            "example",
            "example.com",
            "sub.example.com",
            "my-host.example.com",
            "123.456.com",
            " home ",
            &format!("{label}.{label}.{label}.com"),
        ] {
            assert!(is_valid_domain(domain), "{domain}");
        }
    }

    #[test]
    fn rejects_other_strings_as_domain() {
        let label = "a".repeat(63);
        for domain in [
            "",
            ".example.com",
            "example.com.",
            "example..com",
            "ex--ample.com",
            "-example.com",
            "example-.com",
            "example!.com",
            "exämple.com",
            &"a".repeat(64),
            &format!("{label}.{label}.{label}.{label}"),
        ] {
            assert!(!is_valid_domain(domain), "{domain}");
        }
    }
}
