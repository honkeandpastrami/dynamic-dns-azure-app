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

/// `build.json`, written by `scripts/build-package`.
#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct BuildInfo {
    pub version: String,
    pub commit: String,
}

impl Default for BuildInfo {
    fn default() -> Self {
        Self { version: "dev".into(), commit: "dev".into() }
    }
}

impl BuildInfo {
    /// A missing or invalid file gives version and commit `dev`.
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

/// Why `/api/update` refused a request, in the order it checks.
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

    /// The `reason` field of the event.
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

pub struct Zone {
    pub name: String,
    pub client: azure_core::Result<DnsZone>,
}

impl Zone {
    /// `None` unless both `AZURE_RESOURCE_GROUP` and `AZURE_DNS_ZONE` are set.
    pub fn from_env() -> Option<Self> {
        let var = |name| env::var(name).ok().filter(|value| !value.is_empty());
        let resource_group = var("AZURE_RESOURCE_GROUP")?;
        let name = var("AZURE_DNS_ZONE")?;
        let client = DnsZone::new(&resource_group, &name, var("AZURE_SUBSCRIPTION_ID"));
        Some(Self { name, client })
    }
}

pub struct App {
    /// `None` makes `/api/ready` and `/api/update` answer 500 (reason `config`).
    zone: Option<Zone>,
    build_info: BuildInfo,
}

impl App {
    pub fn new(zone: Option<Zone>, build_info: BuildInfo) -> Self {
        Self { zone, build_info }
    }

    pub fn health(&self) -> Response {
        #[derive(Serialize)]
        struct Health<'a> {
            status: &'a str,
            version: &'a str,
            commit: &'a str,
        }
        let BuildInfo { version, commit } = &self.build_info;
        Response::json(200, &Health { status: "OK", version, commit })
    }

    /// Checks that the managed identity can read the DNS zone.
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
            // Either IP version; `ipv6` takes precedence over an IPv6 address found here.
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

/// Adds one line per change to `lines` and stops at the first failure. The error is the line for the caller.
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
