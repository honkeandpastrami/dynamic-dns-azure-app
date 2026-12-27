use ddns::request::HttpRequest;

fn request(query: &[(&str, &str)], headers: &[(&str, &str)]) -> HttpRequest {
    HttpRequest {
        query: query.iter().map(|&(k, v)| (k.into(), v.into())).collect(),
        headers: headers.iter().map(|&(k, v)| (k.into(), vec![v.into()])).collect(),
    }
}

#[test]
fn client_ip_prefers_the_parameter() {
    let forwarded = [("X-Forwarded-For", "9.9.9.9")];
    assert_eq!(request(&[("ip", "1.2.3.4")], &forwarded).client_ip().unwrap(), "1.2.3.4");
    assert_eq!(request(&[("ip", " 1.2.3.4 ")], &[]).client_ip().unwrap(), "1.2.3.4");
    assert_eq!(request(&[("ip", " ")], &forwarded).client_ip().unwrap(), "9.9.9.9");
}

#[test]
fn client_ip_falls_back_to_the_first_forwarded_hop() {
    for (value, ip) in [
        ("1.2.3.4", Some("1.2.3.4")),
        ("1.2.3.4:5678", Some("1.2.3.4")),
        ("2001:db8::1", Some("2001:db8::1")),
        ("[2001:db8::1]:5678", Some("2001:db8::1")),
        ("[2001:db8::1]", Some("2001:db8::1")),
        ("5.6.7.8:99, 10.0.0.1", Some("5.6.7.8")),
        ("5.6.7.8, 10.0.0.1", Some("5.6.7.8")),
        ("", None),
        (" , 1.2.3.4", None),
        ("[]", None),
        (":80", None),
    ] {
        assert_eq!(request(&[], &[("x-forwarded-for", value)]).client_ip().as_deref(), ip, "{value}");
    }
    assert_eq!(request(&[], &[]).client_ip(), None);
}

#[test]
fn repeated_headers_use_the_first_value() {
    let mut request = request(&[], &[]);
    request.headers.insert("X-Forwarded-For".into(), vec!["1.1.1.1".into(), "2.2.2.2".into()]);
    assert_eq!(request.client_ip().unwrap(), "1.1.1.1");
}

#[test]
fn flags_ignore_case() {
    let request = request(&[("clear", "TRUE"), ("verbose", "1")], &[]);
    assert!(request.flag("clear"));
    assert!(!request.flag("verbose"));
    assert!(!request.flag("absent"));
}
