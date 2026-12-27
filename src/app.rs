use std::{env, fs, path::Path, time::Instant};

use azure_core::{Uuid, error::ErrorKind};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    dns::{DnsZone, RecordType, describe},
    request::HttpRequest,
    telemetry::Log,
    validators::{is_valid_domain, parse_ip},
};

const LOGGED_HEADER_CHARS: usize = 200;

pub struct Config {
    pub resource_group: Option<String>,
    pub dns_zone: Option<String>,
    pub subscription_id: Option<String>,
}

impl Config {
    pub fn from_env() -> Self {
        let var = |name| env::var(name).ok().filter(|value| !value.is_empty());
        Self {
            resource_group: var("AZURE_RESOURCE_GROUP"),
            dns_zone: var("AZURE_DNS_ZONE"),
            subscription_id: var("AZURE_SUBSCRIPTION_ID"),
        }
    }
}

/// Version and commit stamped into build.json at release time.
#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct BuildInfo {
    version: String,
    commit: String,
}

impl Default for BuildInfo {
    fn default() -> Self {
        Self { version: "dev".into(), commit: "dev".into() }
    }
}

impl BuildInfo {
    /// Read `path`; a missing or corrupt file means a dev build.
    pub fn load(path: &Path) -> Self {
        fs::read(path).ok().and_then(|json| serde_json::from_slice(&json).ok()).unwrap_or_default()
    }
}

#[derive(Debug, PartialEq)]
pub struct Response {
    pub status: u16,
    pub content_type: &'static str,
    pub body: String,
}

impl Response {
    fn text(status: u16, body: impl Into<String>) -> Self {
        Self { status, content_type: "text/plain; charset=utf-8", body: body.into() }
    }

    fn json(status: u16, body: &impl Serialize) -> Self {
        let body = serde_json::to_string(body).expect("response bodies serialize");
        Self { status, content_type: "application/json", body }
    }
}

/// Why `/api/update` refused a request.
#[derive(Debug, PartialEq)]
enum Rejection {
    Config,
    MissingDomain,
    InvalidDomain,
    InvalidIp(String),
    NoIp,
    InvalidIpv6(String),
}

impl Rejection {
    fn status(&self) -> u16 {
        if *self == Self::Config { 500 } else { 400 }
    }

    /// The `reason` in the event; the workbook groups by it.
    fn reason(&self) -> &'static str {
        match self {
            Self::Config => "config",
            Self::MissingDomain => "missing_domain",
            Self::InvalidDomain => "invalid_domain",
            Self::InvalidIp(_) => "invalid_ip",
            Self::NoIp => "no_ip",
            Self::InvalidIpv6(_) => "invalid_ipv6",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::Config => "Configuration error: Missing required environment variables".into(),
            Self::MissingDomain => "Please pass 'domain' in the query string".into(),
            Self::InvalidDomain => "Invalid domain".into(),
            Self::InvalidIp(ip) => format!("Invalid IP address: {ip}"),
            Self::NoIp => "No IP address provided".into(),
            Self::InvalidIpv6(ip) => format!("Invalid IPv6 address: {ip}"),
        }
    }
}

/// What a valid `/api/update` call asks for.
#[derive(Debug, PartialEq)]
enum Action {
    Clear,
    Update { ipv4: Option<String>, ipv6: Option<String> },
}

impl Action {
    fn name(&self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Update { .. } => "update",
        }
    }

    fn ip_family(&self) -> Option<&'static str> {
        match self {
            Self::Update { ipv4: Some(_), ipv6: Some(_) } => Some("v4+v6"),
            Self::Update { ipv4: Some(_), .. } => Some("v4"),
            Self::Update { ipv6: Some(_), .. } => Some("v6"),
            _ => None,
        }
    }
}

struct Zone {
    name: String,
    client: azure_core::Result<DnsZone>,
}

pub struct App {
    build_info: BuildInfo,
    /// `None` if the resource group or the zone is not configured.
    zone: Option<Zone>,
}

impl App {
    pub fn new(config: Config, build_info: BuildInfo) -> Self {
        let zone = config.resource_group.zip(config.dns_zone).map(|(resource_group, name)| Zone {
            client: DnsZone::new(&resource_group, &name, config.subscription_id),
            name,
        });
        Self { build_info, zone }
    }

    #[cfg(test)]
    pub fn with_dns_zone(zone: Option<DnsZone>, build_info: BuildInfo) -> Self {
        Self { build_info, zone: zone.map(|client| Zone { name: "zone.com".into(), client: Ok(client) }) }
    }

    pub fn health(&self) -> Response {
        #[derive(Serialize)]
        struct Health<'a> {
            status: &'a str,
            version: &'a str,
            commit: &'a str,
            /// Kept for clients of the Python app that read it.
            python: &'a str,
        }
        let BuildInfo { version, commit } = &self.build_info;
        Response::json(200, &Health { status: "OK", version, commit, python: "n/a" })
    }

    /// Deep check: proves the managed identity can read the DNS zone.
    pub async fn ready(&self, log: &mut Log) -> Response {
        let Some(zone) = &self.zone else {
            return Response::json(500, &json!({"status": "KO", "reason": "config"}));
        };
        let access = match &zone.client {
            Ok(client) => client.check_access().await.map_err(|e| describe(&e)),
            Err(e) => Err(describe(e)),
        };
        match access {
            Ok(()) => Response::json(200, &json!({"status": "OK", "zone": zone.name})),
            Err(e) => {
                log.info(format!("Readiness check failed: {e}"));
                Response::json(503, &json!({"status": "KO", "reason": "dns_access"}))
            }
        }
    }

    pub async fn update(&self, request: &HttpRequest, log: &mut Log) -> Response {
        let started = Instant::now();
        let id = Uuid::new_v4().to_string();
        log.info(format!("[{id}] Dynamic DNS update function processed a request."));

        let (zone, domain, action) = match self.parse_update(request) {
            Ok(update) => update,
            Err(rejection) => return self.reject(request, &rejection, &id, log),
        };
        log.info(format!("[{id}] domain={domain} {action:?}"));

        let dns_started = Instant::now();
        let mut lines = Vec::new();
        let result = apply(zone, domain, &action, &id, &mut lines, log).await;
        let dns_ms = elapsed_ms(dns_started);

        let (outcome, status, verdict) = match result {
            Ok(()) => ("ok", 200, "OK"),
            Err(message) => {
                lines.push(message.into());
                ("error", 500, "KO")
            }
        };
        lines.push(verdict.into());
        log.event(
            &self.build_info.version,
            json!({
                "event": "update",
                "outcome": outcome,
                "status": status,
                "correlation_id": id,
                "domain": domain,
                "action": action.name(),
                "ip_family": action.ip_family(),
                "dns_ms": dns_ms,
                "total_ms": elapsed_ms(started),
            }),
        );
        Response::text(status, if request.flag("verbose") { lines.join("\n") } else { verdict.into() })
    }

    fn parse_update<'a>(&'a self, request: &'a HttpRequest) -> Result<(&'a Zone, &'a str, Action), Rejection> {
        let zone = self.zone.as_ref().ok_or(Rejection::Config)?;
        let domain = request.param("domain").ok_or(Rejection::MissingDomain)?;
        if !is_valid_domain(domain) {
            return Err(Rejection::InvalidDomain);
        }

        let clear = request.flag("clear");
        let mut ipv4 = None;
        let mut ipv6 = request
            .param("ipv6")
            .map(str::to_owned)
            .or_else(|| request.header("X-Forwarded-For-IPv6"))
            .or_else(|| request.header("X-Real-IP-IPv6"));

        if !clear {
            // `ip` and X-Forwarded-For can hold either version; an explicit `ipv6` wins over an IPv6 found there.
            if let Some(ip) = request.client_ip() {
                match parse_ip(&ip) {
                    None => return Err(Rejection::InvalidIp(ip)),
                    Some(address) if address.is_ipv4() => ipv4 = Some(ip),
                    Some(_) => ipv6 = ipv6.or(Some(ip)),
                }
            }
            if ipv4.is_none() && ipv6.is_none() {
                return Err(Rejection::NoIp);
            }
        }
        if let Some(ip) = ipv6.as_ref().filter(|ip| parse_ip(ip).is_none()) {
            return Err(Rejection::InvalidIpv6(ip.clone()));
        }

        Ok((zone, domain, if clear { Action::Clear } else { Action::Update { ipv4, ipv6 } }))
    }

    /// Log why a request was refused, with the headers needed to diagnose it, and build the response.
    fn reject(&self, request: &HttpRequest, rejection: &Rejection, id: &str, log: &mut Log) -> Response {
        let header =
            |name| -> String { request.header(name).unwrap_or_default().chars().take(LOGGED_HEADER_CHARS).collect() };
        log.event(
            &self.build_info.version,
            json!({
                "event": "update",
                "outcome": "rejected",
                "reason": rejection.reason(),
                "status": rejection.status(),
                "correlation_id": id,
                "xff": header("X-Forwarded-For"),
                "user_agent": header("User-Agent"),
            }),
        );
        Response::text(rejection.status(), rejection.message())
    }
}

/// Apply `action` in the zone, adding one line per change to `lines`. It stops at the first failure and returns the
/// line to show the caller.
async fn apply(
    zone: &Zone,
    domain: &str,
    action: &Action,
    id: &str,
    lines: &mut Vec<String>,
    log: &mut Log,
) -> Result<(), &'static str> {
    let client = match &zone.client {
        Ok(client) => client.subscription_id().await.map(|_| client).map_err(|e| describe(&e)),
        Err(e) => Err(describe(e)),
    }
    .map_err(|e| {
        log.info(format!("[{id}] Could not create DNS client: {e}"));
        "An unexpected error occurred"
    })?;

    let result = match action {
        Action::Clear => clear(client, domain, lines).await,
        Action::Update { ipv4, ipv6 } => update(client, domain, ipv4.as_deref(), ipv6.as_deref(), lines).await,
    };
    result.map_err(|e| {
        if matches!(e.kind(), ErrorKind::HttpResponse { .. } | ErrorKind::Credential) {
            log.info(format!("[{id}] Azure API error for {domain}: {}", describe(&e)));
            "Failed to update DNS record"
        } else {
            log.info(format!("[{id}] Unexpected error updating {domain}: {}", describe(&e)));
            "An unexpected error occurred"
        }
    })
}

async fn clear(client: &DnsZone, domain: &str, lines: &mut Vec<String>) -> azure_core::Result<()> {
    for record_type in [RecordType::A, RecordType::Aaaa] {
        let deleted = client.delete_record(domain, record_type).await?;
        let name = record_type.name();
        lines.push(if deleted {
            format!("Cleared {name} record for {domain}")
        } else {
            format!("No {name} record to clear for {domain}")
        });
    }
    Ok(())
}

async fn update(
    client: &DnsZone,
    domain: &str,
    ipv4: Option<&str>,
    ipv6: Option<&str>,
    lines: &mut Vec<String>,
) -> azure_core::Result<()> {
    for (record_type, ip) in [(RecordType::A, ipv4), (RecordType::Aaaa, ipv6)] {
        if let Some(ip) = ip {
            client.set_record(domain, record_type, ip).await?;
            lines.push(format!("Updated {} record for {domain} to {ip}", record_type.name()));
        }
    }
    Ok(())
}

fn elapsed_ms(since: Instant) -> u64 {
    since.elapsed().as_millis().try_into().unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use azure_core::http::Method;
    use serde_json::Value;

    use super::*;
    use crate::testing::{FakeArm, app, dns_zone};

    fn request(query: &[(&str, &str)], headers: &[(&str, &str)]) -> HttpRequest {
        HttpRequest {
            query: query.iter().map(|&(k, v)| (k.into(), v.into())).collect(),
            headers: headers.iter().map(|&(k, v)| (k.into(), vec![v.into()])).collect(),
        }
    }

    /// Call `/api/update`; returns the response and the single event it logged.
    async fn update(app: &App, query: &[(&str, &str)], headers: &[(&str, &str)]) -> (Response, Value) {
        let mut log = Log::default();
        let response = app.update(&request(query, headers), &mut log).await;
        let lines = log.into_lines();
        let events: Vec<_> = lines.iter().filter_map(|line| line.strip_prefix("ddns_event ")).collect();
        let [event] = events[..] else { panic!("expected one event in {lines:?}") };
        (response, serde_json::from_str(event).unwrap())
    }

    fn unconfigured() -> App {
        App::with_dns_zone(None, BuildInfo::default())
    }

    #[tokio::test]
    async fn rejections_name_the_first_problem() {
        for (query, headers, reason, message) in [
            (&[][..], &[][..], "missing_domain", "Please pass 'domain' in the query string"),
            (&[("domain", "")], &[], "missing_domain", "Please pass 'domain' in the query string"),
            (&[("domain", "bad!domain"), ("ip", "1.2.3.4")], &[], "invalid_domain", "Invalid domain"),
            (&[("domain", "home")], &[], "no_ip", "No IP address provided"),
            (&[("domain", "home"), ("ip", "999.1.1.1")], &[], "invalid_ip", "Invalid IP address: 999.1.1.1"),
            (&[("domain", "home")], &[("X-Forwarded-For", "junk")], "invalid_ip", "Invalid IP address: junk"),
            (&[("domain", "home"), ("ipv6", "nope")], &[], "invalid_ipv6", "Invalid IPv6 address: nope"),
            (&[("domain", "home"), ("ipv6", "x"), ("clear", "true")], &[], "invalid_ipv6", "Invalid IPv6 address: x"),
        ] {
            let arm = FakeArm::default();
            let (response, event) = update(&app(&arm), query, headers).await;
            assert_eq!(response, Response::text(400, message));
            assert_eq!(event["outcome"], "rejected");
            assert_eq!(event["reason"], reason);
            assert_eq!(event["status"], 400);
            assert!(arm.requests().is_empty());
        }
    }

    #[tokio::test]
    async fn missing_configuration_is_a_server_error() {
        let (response, event) = update(&unconfigured(), &[], &[]).await;
        assert_eq!(response, Response::text(500, "Configuration error: Missing required environment variables"));
        assert_eq!(event["reason"], "config");
    }

    #[tokio::test]
    async fn rejection_event_has_the_diagnostic_headers() {
        let forwarded = "é".repeat(1000);
        let headers = [("x-forwarded-for", forwarded.as_str()), ("User-Agent", "x\n[evil] rejected")];
        let mut log = Log::default();
        app(&FakeArm::default()).update(&request(&[], &headers), &mut log).await;
        let line = log.into_lines().pop().unwrap();
        assert!(!line.contains('\n'));
        let mut event: Value = serde_json::from_str(line.strip_prefix("ddns_event ").unwrap()).unwrap();
        assert!(event["correlation_id"].take().is_string());
        assert_eq!(
            event,
            json!({
                "event": "update",
                "outcome": "rejected",
                "reason": "missing_domain",
                "status": 400,
                "correlation_id": null,
                "xff": "é".repeat(200),
                "user_agent": "x\n[evil] rejected",
                "version": "dev",
            })
        );
    }

    #[tokio::test]
    async fn updates_both_records() {
        let arm = FakeArm::default();
        let query = [("domain", "home"), ("ip", "1.2.3.4"), ("ipv6", "2001:db8::1"), ("verbose", "True")];
        let (response, event) = update(&app(&arm), &query, &[("X-Forwarded-For", "9.9.9.9:1")]).await;
        assert_eq!(
            response,
            Response::text(
                200,
                "Updated A record for home to 1.2.3.4\nUpdated AAAA record for home to 2001:db8::1\nOK"
            )
        );
        assert_eq!(arm.requests().len(), 2);
        assert_eq!(event["outcome"], "ok");
        assert_eq!(event["status"], 200);
        assert_eq!(event["domain"], "home");
        assert_eq!(event["action"], "update");
        assert_eq!(event["ip_family"], "v4+v6");
        assert!(event["dns_ms"].is_u64() && event["total_ms"].is_u64());
    }

    #[tokio::test]
    async fn addresses_go_to_the_record_of_their_version() {
        for (query, headers, family, lines) in [
            (&[][..], &[("X-Forwarded-For", "203.0.113.7:51234")][..], "v4", "A record for home to 203.0.113.7"),
            (&[], &[("X-Forwarded-For", "[2001:db8::1]:5")], "v6", "AAAA record for home to 2001:db8::1"),
            (&[("ip", "2001:db8::1")], &[], "v6", "AAAA record for home to 2001:db8::1"),
            (&[("ip", "2001:db8::1"), ("ipv6", "2001:db8::2")], &[], "v6", "AAAA record for home to 2001:db8::2"),
            (&[], &[("X-Forwarded-For-IPv6", "2001:db8::3")], "v6", "AAAA record for home to 2001:db8::3"),
            (&[], &[("X-Real-IP-IPv6", "2001:db8::4")], "v6", "AAAA record for home to 2001:db8::4"),
        ] {
            let query = [&[("domain", "home"), ("verbose", "true")], query].concat();
            let (response, event) = update(&app(&FakeArm::default()), &query, headers).await;
            assert_eq!(response, Response::text(200, format!("Updated {lines}\nOK")));
            assert_eq!(event["ip_family"], family);
        }
    }

    #[tokio::test]
    async fn clear_deletes_both_records_and_ignores_the_ip() {
        let arm = FakeArm::new([(200, ""), (404, "")]);
        let query = [("domain", "home"), ("clear", "true"), ("verbose", "true")];
        let (response, event) = update(&app(&arm), &query, &[("X-Forwarded-For", "garbage")]).await;
        assert_eq!(response, Response::text(200, "Cleared A record for home\nNo AAAA record to clear for home\nOK"));
        assert!(arm.requests().iter().all(|request| request.method == Method::Delete));
        assert_eq!(event["action"], "clear");
        assert_eq!(event["ip_family"], Value::Null);
    }

    #[tokio::test]
    async fn failures_are_reported() {
        let query = [("domain", "home"), ("ip", "1.2.3.4"), ("ipv6", "2001:db8::1")];
        let arm = FakeArm::new([(403, "")]);
        let (response, event) = update(&app(&arm), &query, &[]).await;
        assert_eq!(response, Response::text(500, "KO"));
        assert_eq!(event["outcome"], "error");
        assert_eq!(event["status"], 500);
        assert_eq!(arm.requests().len(), 1, "stops at the first failure");

        let verbose = [&query[..], &[("verbose", "true")]].concat();
        let (response, _) = update(&app(&FakeArm::new([(200, ""), (403, "")])), &verbose, &[]).await;
        assert_eq!(
            response,
            Response::text(500, "Updated A record for home to 1.2.3.4\nFailed to update DNS record\nKO")
        );
    }

    #[tokio::test]
    async fn subscription_lookup_failure_is_unexpected() {
        let app = App::with_dns_zone(Some(dns_zone(&FakeArm::new([(403, "")]), None)), BuildInfo::default());
        let query = [("domain", "home"), ("ip", "1.2.3.4"), ("verbose", "true")];
        let (response, event) = update(&app, &query, &[]).await;
        assert_eq!(response, Response::text(500, "An unexpected error occurred\nKO"));
        assert_eq!(event["outcome"], "error");
    }

    #[tokio::test]
    async fn ready_checks_the_zone() {
        let mut log = Log::default();
        let response = app(&FakeArm::default()).ready(&mut log).await;
        assert_eq!(response, Response::json(200, &json!({"status": "OK", "zone": "zone.com"})));

        let response = app(&FakeArm::new([(403, "")])).ready(&mut log).await;
        assert_eq!(response, Response::json(503, &json!({"status": "KO", "reason": "dns_access"})));

        let response = unconfigured().ready(&mut log).await;
        assert_eq!(response, Response::json(500, &json!({"status": "KO", "reason": "config"})));
    }

    #[test]
    fn build_info_reaches_health() {
        let path = env::temp_dir().join(format!("build-{}.json", Uuid::new_v4()));
        let health = |build_info| App::with_dns_zone(None, build_info).health().body;
        let dev = r#"{"status":"OK","version":"dev","commit":"dev","python":"n/a"}"#;
        assert_eq!(health(BuildInfo::load(&path)), dev);

        fs::write(&path, "not json").unwrap();
        assert_eq!(health(BuildInfo::load(&path)), dev);

        fs::write(&path, r#"{"version": "1.2.3", "commit": "abc1234", "built_at": "now"}"#).unwrap();
        assert_eq!(
            health(BuildInfo::load(&path)),
            r#"{"status":"OK","version":"1.2.3","commit":"abc1234","python":"n/a"}"#
        );
        fs::remove_file(&path).unwrap();
    }

    #[tokio::test]
    async fn events_carry_the_version() {
        let build_info = BuildInfo { version: "1.2.3".into(), commit: "abc1234".into() };
        let (_, event) = update(&App::with_dns_zone(None, build_info), &[], &[]).await;
        assert_eq!(event["version"], "1.2.3");
    }
}
