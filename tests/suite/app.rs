use std::{env, fs};

use azure_core::{Uuid, http::Method};
use ddns::{
    app::{App, BuildInfo, Response},
    request::HttpRequest,
    telemetry::Log,
};
use serde_json::{Value, json};

use crate::fake_arm::{FakeArm, app, app_with, dns_zone};

fn request(query: &[(&str, &str)], headers: &[(&str, &str)]) -> HttpRequest {
    HttpRequest {
        query: query.iter().map(|&(k, v)| (k.into(), v.into())).collect(),
        headers: headers.iter().map(|&(k, v)| (k.into(), vec![v.into()])).collect(),
    }
}

/// Returns the response and the one event it logged.
async fn update(app: &App, query: &[(&str, &str)], headers: &[(&str, &str)]) -> (Response, Value) {
    let mut log = Log::default();
    let response = app.update(&request(query, headers), &mut log).await;
    let lines = log.into_lines();
    let events: Vec<_> = lines.iter().filter_map(|line| line.strip_prefix("ddns_event ")).collect();
    let [event] = events[..] else { panic!("expected one event in {lines:?}") };
    (response, serde_json::from_str(event).unwrap())
}

fn text(status: u16, body: &str) -> Response {
    Response { status, content_type: "text/plain; charset=utf-8", body: body.into() }
}

fn json(status: u16, body: &Value) -> Response {
    Response { status, content_type: "application/json", body: body.to_string() }
}

fn unconfigured() -> App {
    App::new(None, BuildInfo::default())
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
        assert_eq!(response, text(400, message));
        assert_eq!(event["outcome"], "rejected");
        assert_eq!(event["reason"], reason);
        assert_eq!(event["status"], 400);
        assert!(arm.requests().is_empty());
    }
}

#[tokio::test]
async fn missing_configuration_is_a_server_error() {
    let (response, event) = update(&unconfigured(), &[], &[]).await;
    assert_eq!(response, text(500, "Configuration error: Missing required environment variables"));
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
        text(200, "Updated A record for home to 1.2.3.4\nUpdated AAAA record for home to 2001:db8::1\nOK")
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
        assert_eq!(response, text(200, &format!("Updated {lines}\nOK")));
        assert_eq!(event["ip_family"], family);
    }
}

#[tokio::test]
async fn clear_deletes_both_records_and_ignores_the_ip() {
    let arm = FakeArm::new([(200, ""), (404, "")]);
    let query = [("domain", "home"), ("clear", "true"), ("verbose", "true")];
    let (response, event) = update(&app(&arm), &query, &[("X-Forwarded-For", "garbage")]).await;
    assert_eq!(response, text(200, "Cleared A record for home\nNo AAAA record to clear for home\nOK"));
    assert!(arm.requests().iter().all(|request| request.method == Method::Delete));
    assert_eq!(event["action"], "clear");
    assert_eq!(event["ip_family"], Value::Null);
}

#[tokio::test]
async fn failures_are_reported() {
    let query = [("domain", "home"), ("ip", "1.2.3.4"), ("ipv6", "2001:db8::1")];
    let arm = FakeArm::new([(403, "")]);
    let (response, event) = update(&app(&arm), &query, &[]).await;
    assert_eq!(response, text(500, "KO"));
    assert_eq!(event["outcome"], "error");
    assert_eq!(event["status"], 500);
    assert_eq!(arm.requests().len(), 1, "stops at the first failure");

    let verbose = [&query[..], &[("verbose", "true")]].concat();
    let (response, _) = update(&app(&FakeArm::new([(200, ""), (403, "")])), &verbose, &[]).await;
    assert_eq!(response, text(500, "Updated A record for home to 1.2.3.4\nFailed to update DNS record\nKO"));
}

#[tokio::test]
async fn subscription_lookup_failure_is_unexpected() {
    let app = app_with(dns_zone(&FakeArm::new([(403, "")]), None));
    let query = [("domain", "home"), ("ip", "1.2.3.4"), ("verbose", "true")];
    let (response, event) = update(&app, &query, &[]).await;
    assert_eq!(response, text(500, "An unexpected error occurred\nKO"));
    assert_eq!(event["outcome"], "error");
}

#[tokio::test]
async fn ready_checks_the_zone() {
    let mut log = Log::default();
    let response = app(&FakeArm::default()).ready(&mut log).await;
    assert_eq!(response, json(200, &json!({"status": "OK", "zone": "zone.com"})));

    let response = app(&FakeArm::new([(403, "")])).ready(&mut log).await;
    assert_eq!(response, json(503, &json!({"status": "KO", "reason": "dns_access"})));

    let response = unconfigured().ready(&mut log).await;
    assert_eq!(response, json(500, &json!({"status": "KO", "reason": "config"})));
}

#[test]
fn build_info_reaches_health() {
    let path = env::temp_dir().join(format!("build-{}.json", Uuid::new_v4()));
    let health = |build_info| App::new(None, build_info).health().body;
    let dev = r#"{"status":"OK","version":"dev","commit":"dev"}"#;
    assert_eq!(health(BuildInfo::load(&path)), dev);

    fs::write(&path, "not json").unwrap();
    assert_eq!(health(BuildInfo::load(&path)), dev);

    fs::write(&path, r#"{"version": "1.2.3", "commit": "abc1234", "built_at": "now"}"#).unwrap();
    assert_eq!(health(BuildInfo::load(&path)), r#"{"status":"OK","version":"1.2.3","commit":"abc1234"}"#);
    fs::remove_file(&path).unwrap();
}

#[tokio::test]
async fn events_carry_the_version() {
    let build_info = BuildInfo { version: "1.2.3".into(), commit: "abc1234".into() };
    let (_, event) = update(&App::new(None, build_info), &[], &[]).await;
    assert_eq!(event["version"], "1.2.3");
}
