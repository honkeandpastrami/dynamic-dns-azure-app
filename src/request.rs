use std::collections::HashMap;

use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct HttpRequest {
    /// Decoded; names are case-sensitive.
    pub query: HashMap<String, String>,
    pub headers: HashMap<String, Vec<String>>,
}

impl HttpRequest {
    /// `None` if absent or empty.
    pub fn param(&self, name: &str) -> Option<&str> {
        self.query.get(name).map(String::as_str).filter(|value| !value.is_empty())
    }

    /// True if the parameter is `true`, in any case.
    pub fn flag(&self, name: &str) -> bool {
        self.param(name).is_some_and(|value| value.eq_ignore_ascii_case("true"))
    }

    /// `None` if absent or empty. Names are case-insensitive; repeated headers are joined with commas.
    pub fn header(&self, name: &str) -> Option<String> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, values)| values.join(","))
            .filter(|value| !value.is_empty())
    }

    /// The `ip` parameter, else the first `X-Forwarded-For` hop.
    pub fn client_ip(&self) -> Option<String> {
        self.param("ip")
            .map(str::trim)
            .filter(|ip| !ip.is_empty())
            .map(str::to_owned)
            .or_else(|| parse_forwarded_ip(&self.header("X-Forwarded-For")?).map(str::to_owned))
    }
}

/// The first hop, without its port: `1.2.3.4:51234`, `[2001:db8::1]:51234` and bare addresses are accepted.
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
