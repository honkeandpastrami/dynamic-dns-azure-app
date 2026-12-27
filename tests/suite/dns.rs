use azure_core::http::Method;
use ddns::dns::{RecordType, describe};
use serde_json::json;

use crate::fake_arm::{FakeArm, SUBSCRIPTION, dns_zone};

const ZONE_URL: &str =
    "https://management.azure.com/subscriptions/sub/resourceGroups/rg/providers/Microsoft.Network/dnsZones/zone.com";

#[tokio::test]
async fn sets_an_a_record() {
    let arm = FakeArm::default();
    dns_zone(&arm, Some(SUBSCRIPTION)).set_record("home", RecordType::A, "1.2.3.4").await.unwrap();
    let [request] = &arm.requests()[..] else { panic!("expected one request") };
    assert_eq!(request.method, Method::Put);
    assert_eq!(request.url, format!("{ZONE_URL}/A/home?api-version=2018-05-01"));
    assert_eq!(request.authorization, "Bearer token");
    assert_eq!(request.body, json!({"properties": {"TTL": 300, "ARecords": [{"ipv4Address": "1.2.3.4"}]}}));
}

#[tokio::test]
async fn sets_an_aaaa_record() {
    let arm = FakeArm::default();
    dns_zone(&arm, Some(SUBSCRIPTION)).set_record("home", RecordType::Aaaa, "2001:db8::1").await.unwrap();
    let [request] = &arm.requests()[..] else { panic!("expected one request") };
    assert_eq!(request.url, format!("{ZONE_URL}/AAAA/home?api-version=2018-05-01"));
    assert_eq!(request.body, json!({"properties": {"TTL": 300, "AAAARecords": [{"ipv6Address": "2001:db8::1"}]}}));
}

#[tokio::test]
async fn record_names_cannot_escape_their_path_segment() {
    let arm = FakeArm::default();
    dns_zone(&arm, Some(SUBSCRIPTION)).set_record("a/b ?c\n", RecordType::A, "1.2.3.4").await.unwrap();
    assert_eq!(arm.requests()[0].url, format!("{ZONE_URL}/A/a%2Fb%20%3Fc%0A?api-version=2018-05-01"));
}

#[tokio::test]
async fn delete_reports_whether_the_record_existed() {
    let arm = FakeArm::new([(200, ""), (204, ""), (404, ""), (403, "")]);
    let zone = dns_zone(&arm, Some(SUBSCRIPTION));
    assert!(zone.delete_record("home", RecordType::A).await.unwrap());
    assert!(zone.delete_record("home", RecordType::A).await.unwrap());
    assert!(!zone.delete_record("home", RecordType::A).await.unwrap());
    assert!(zone.delete_record("home", RecordType::A).await.is_err());
    assert_eq!(arm.requests()[0].method, Method::Delete);
}

#[tokio::test(start_paused = true)]
async fn temporary_failures_are_retried() {
    let arm = FakeArm::new([(429, ""), (503, ""), (500, ""), (200, "{}")]);
    dns_zone(&arm, Some(SUBSCRIPTION)).check_access().await.unwrap();
    assert_eq!(arm.requests().len(), 4);
}

#[tokio::test(start_paused = true)]
async fn retries_are_limited() {
    let arm = FakeArm::new([(503, ""); 10]);
    assert!(dns_zone(&arm, Some(SUBSCRIPTION)).check_access().await.is_err());
    assert_eq!(arm.requests().len(), 4);
}

#[tokio::test]
async fn descriptions_name_the_status_and_the_message() {
    let arm = FakeArm::new([(403, r#"{"error": {"code": "Denied", "message": "no access"}}"#)]);
    let error = dns_zone(&arm, Some(SUBSCRIPTION)).check_access().await.unwrap_err();
    let description = describe(&error);
    for part in ["Forbidden", "Denied", "no access"] {
        assert!(description.contains(part), "{description}");
    }
}

#[tokio::test]
async fn a_given_subscription_is_not_looked_up() {
    let arm = FakeArm::default();
    assert_eq!(dns_zone(&arm, Some(SUBSCRIPTION)).subscription_id().await.unwrap(), SUBSCRIPTION);
    assert!(arm.requests().is_empty());
}

#[tokio::test]
async fn finds_the_subscription_once() {
    let arm = FakeArm::new([(200, r#"{"value": [{"subscriptionId": "found"}, {"subscriptionId": "other"}]}"#)]);
    let zone = dns_zone(&arm, None);
    assert_eq!(zone.subscription_id().await.unwrap(), "found");
    assert_eq!(zone.subscription_id().await.unwrap(), "found");
    let [request] = &arm.requests()[..] else { panic!("expected one request") };
    assert_eq!(request.url, "https://management.azure.com/subscriptions?api-version=2016-06-01");
}

#[tokio::test]
async fn fails_without_a_usable_subscription() {
    for (body, message) in [
        (r#"{"value": []}"#, "No subscriptions found for this identity."),
        (r#"{"value": [{"subscriptionId": null}]}"#, "The first subscription has no id."),
    ] {
        let error = dns_zone(&FakeArm::new([(200, body)]), None).subscription_id().await.unwrap_err();
        assert_eq!(error.to_string(), message);
    }
}
