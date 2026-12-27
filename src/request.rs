use std::collections::HashMap;

use serde::Deserialize;

/// The HTTP request as the Functions host describes it.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct HttpRequest {
    /// Decoded query parameters; names are case-sensitive.
    pub query: HashMap<String, String>,
    pub headers: HashMap<String, Vec<String>>,
}

impl HttpRequest {
    /// A query parameter, or `None` if it is absent or empty.
    pub fn param(&self, name: &str) -> Option<&str> {
        self.query.get(name).map(String::as_str).filter(|value| !value.is_empty())
    }

    /// Whether a query parameter is `true`, in any case.
    pub fn flag(&self, name: &str) -> bool {
        self.param(name).is_some_and(|value| value.eq_ignore_ascii_case("true"))
    }

    /// A header by its case-insensitive name, or `None` if it is absent or empty. Repeated headers are joined.
    pub fn header(&self, name: &str) -> Option<String> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, values)| values.join(","))
            .filter(|value| !value.is_empty())
    }

    /// The address to publish: the `ip` parameter, else the caller's address from `X-Forwarded-For`.
    pub fn client_ip(&self) -> Option<String> {
        self.param("ip")
            .map(str::trim)
            .filter(|ip| !ip.is_empty())
            .map(str::to_owned)
            .or_else(|| parse_forwarded_ip(&self.header("X-Forwarded-For")?).map(str::to_owned))
    }
}

/// The first hop of an `X-Forwarded-For` value, without any port suffix.
///
/// Azure front ends may send `1.2.3.4:51234` or `[2001:db8::1]:51234`; bare IPv6 is left untouched.
fn parse_forwarded_ip(value: &str) -> Option<&str> {
    let hop = value.split(',').next()?.trim();
    let ip = if let Some(bracketed) = hop.strip_prefix('[') {
        bracketed.split(']').next()?
    } else if hop.matches(':').count() == 1 {
        hop.split(':').next()?
    } else {
        hop
    };
    Some(ip).filter(|ip| !ip.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn client_ip_falls_back_to_the_forwarded_header() {
        for (header, ip) in [
            ("5.6.7.8, 10.0.0.1", Some("5.6.7.8")),
            ("203.0.113.7:51234", Some("203.0.113.7")),
            ("2001:db8::1", Some("2001:db8::1")),
            ("", None),
        ] {
            assert_eq!(request(&[], &[("x-forwarded-for", header)]).client_ip().as_deref(), ip);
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
    fn parses_forwarded_ips() {
        for (value, ip) in [
            ("1.2.3.4", Some("1.2.3.4")),
            ("1.2.3.4:5678", Some("1.2.3.4")),
            ("2001:db8::1", Some("2001:db8::1")),
            ("[2001:db8::1]:5678", Some("2001:db8::1")),
            ("[2001:db8::1]", Some("2001:db8::1")),
            ("5.6.7.8:99, 10.0.0.1", Some("5.6.7.8")),
            ("", None),
            (" , 1.2.3.4", None),
            ("[]", None),
            (":80", None),
        ] {
            assert_eq!(parse_forwarded_ip(value), ip, "{value}");
        }
    }

    #[test]
    fn flags_ignore_case() {
        let request = request(&[("clear", "TRUE"), ("verbose", "1")], &[]);
        assert!(request.flag("clear"));
        assert!(!request.flag("verbose"));
        assert!(!request.flag("absent"));
    }
}
