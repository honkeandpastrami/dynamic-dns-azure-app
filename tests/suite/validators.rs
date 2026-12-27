use ddns::validators::{is_valid_domain, parse_ip};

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
