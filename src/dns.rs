use std::{env, error::Error as _, fmt::Write, sync::Arc};

use azure_core::{
    Result,
    credentials::TokenCredential,
    error::{Error, ErrorKind},
    http::{
        ClientOptions, Context, ExponentialRetryOptions, Method, Pipeline, RawResponse, Request, RetryOptions,
        StatusCode, Url, policies::auth::BearerTokenAuthorizationPolicy,
    },
    time::Duration,
};
use azure_identity::{DeveloperToolsCredential, ManagedIdentityCredential, ManagedIdentityCredentialOptions};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::OnceCell;

const ENDPOINT: &str = "https://management.azure.com";
const SCOPE: &str = "https://management.azure.com/.default";
const DNS_API_VERSION: &str = "2018-05-01";
const SUBSCRIPTIONS_API_VERSION: &str = "2016-06-01";
const TTL_SECONDS: u32 = 300;

/// What is percent-encoded in a path segment: all but the characters RFC 3986 calls unreserved.
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');

#[derive(Clone, Copy, Debug)]
pub enum RecordType {
    A,
    Aaaa,
}

impl RecordType {
    pub fn name(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::Aaaa => "AAAA",
        }
    }

    fn record_set(self, ip: &str) -> Value {
        match self {
            Self::A => json!({"properties": {"TTL": TTL_SECONDS, "ARecords": [{"ipv4Address": ip}]}}),
            Self::Aaaa => json!({"properties": {"TTL": TTL_SECONDS, "AAAARecords": [{"ipv6Address": ip}]}}),
        }
    }
}

/// A DNS zone, through the Azure Resource Manager REST API.
pub struct DnsZone {
    pipeline: Pipeline,
    resource_group: String,
    zone: String,
    subscription_id: OnceCell<String>,
}

impl DnsZone {
    /// Without a `subscription_id`, the first subscription the identity can see is used.
    pub fn new(resource_group: &str, zone: &str, subscription_id: Option<String>) -> Result<Self> {
        let options = client_options();
        let credential = credential(options.clone())?;
        Ok(Self::with_client(resource_group, zone, subscription_id, credential, options))
    }

    pub fn with_client(
        resource_group: &str,
        zone: &str,
        subscription_id: Option<String>,
        credential: Arc<dyn TokenCredential>,
        options: ClientOptions,
    ) -> Self {
        let auth = Arc::new(BearerTokenAuthorizationPolicy::new(credential, [SCOPE]));
        Self {
            pipeline: Pipeline::new(
                option_env!("CARGO_PKG_NAME"),
                option_env!("CARGO_PKG_VERSION"),
                options,
                Vec::new(),
                vec![auth],
                None,
            ),
            resource_group: resource_group.into(),
            zone: zone.into(),
            subscription_id: OnceCell::new_with(subscription_id),
        }
    }

    /// The subscription holding the zone, looked up once if it was not given.
    pub async fn subscription_id(&self) -> Result<&str> {
        self.subscription_id.get_or_try_init(|| self.find_subscription()).await.map(String::as_str)
    }

    /// Read the zone, to prove the identity has access to it.
    pub async fn check_access(&self) -> Result<()> {
        let url = self.zone_url(&[]).await?;
        self.send(Request::new(url, Method::Get)).await?;
        Ok(())
    }

    /// Create or replace the record set `name` with the single address `ip`.
    pub async fn set_record(&self, name: &str, record_type: RecordType, ip: &str) -> Result<()> {
        let mut request = Request::new(self.zone_url(&[record_type.name(), name]).await?, Method::Put);
        request.insert_header("content-type", "application/json");
        request.set_json(&record_type.record_set(ip))?;
        self.send(request).await?;
        Ok(())
    }

    /// Delete the record set `name`. Returns false if Azure reports it as not found.
    pub async fn delete_record(&self, name: &str, record_type: RecordType) -> Result<bool> {
        let request = Request::new(self.zone_url(&[record_type.name(), name]).await?, Method::Delete);
        match self.send(request).await {
            Ok(_) => Ok(true),
            Err(e) if matches!(e.kind(), ErrorKind::HttpResponse { status: StatusCode::NotFound, .. }) => Ok(false),
            Err(e) => Err(e),
        }
    }

    async fn find_subscription(&self) -> Result<String> {
        #[derive(Deserialize)]
        struct Subscriptions {
            value: Vec<Subscription>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Subscription {
            subscription_id: Option<String>,
        }

        let url = arm_url(&["subscriptions"], SUBSCRIPTIONS_API_VERSION)?;
        let response = self.send(Request::new(url, Method::Get)).await?;
        let subscriptions: Subscriptions = serde_json::from_slice(response.body())?;
        let first = subscriptions
            .value
            .into_iter()
            .next()
            .ok_or_else(|| Error::with_message(ErrorKind::Other, "No subscriptions found for this identity."))?;
        first
            .subscription_id
            .filter(|id| !id.is_empty())
            .ok_or_else(|| Error::with_message(ErrorKind::Other, "The first subscription has no id."))
    }

    async fn zone_url(&self, child: &[&str]) -> Result<Url> {
        let subscription_id = self.subscription_id().await?;
        let mut path = vec![
            "subscriptions",
            subscription_id,
            "resourceGroups",
            &self.resource_group,
            "providers",
            "Microsoft.Network",
            "dnsZones",
            &self.zone,
        ];
        path.extend(child);
        arm_url(&path, DNS_API_VERSION)
    }

    /// Send a request with authentication and retries. Any status outside 2xx is an error.
    async fn send(&self, mut request: Request) -> Result<RawResponse> {
        request.insert_header("accept", "application/json");
        self.pipeline.send(&Context::default(), &mut request, None).await
    }
}

fn arm_url(path: &[&str], api_version: &str) -> Result<Url> {
    let path: Vec<_> = path.iter().map(|segment| utf8_percent_encode(segment, SEGMENT).to_string()).collect();
    Ok(Url::parse(&format!("{ENDPOINT}/{}?api-version={api_version}", path.join("/")))?)
}

/// An error with its causes on one line; the message alone often says only which step failed.
pub fn describe(error: &Error) -> String {
    let mut description = format!("{}: {error}", error.kind());
    let mut source = error.source();
    while let Some(cause) = source {
        let _ = write!(description, ": {cause}");
        source = cause.source();
    }
    description
}

/// Retries transport errors and statuses 408, 429, 500, 502, 503 and 504, honoring `Retry-After`. No retry starts after
/// 30 s, because the host ends a call after one minute (host.json).
pub fn client_options() -> ClientOptions {
    ClientOptions {
        retry: RetryOptions::exponential(ExponentialRetryOptions {
            initial_delay: Duration::milliseconds(400),
            max_retries: 3,
            max_total_elapsed: Duration::seconds(30),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The app's system-assigned identity on Azure, the developer's `az` or `azd` login elsewhere.
fn credential(client_options: ClientOptions) -> Result<Arc<dyn TokenCredential>> {
    if env::var_os("IDENTITY_ENDPOINT").is_some() {
        let options = ManagedIdentityCredentialOptions { client_options, ..Default::default() };
        Ok(ManagedIdentityCredential::new(Some(options))?)
    } else {
        Ok(DeveloperToolsCredential::new(None)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeArm, SUBSCRIPTION, dns_zone};

    const ZONE_PATH: &str = "/subscriptions/sub/resourceGroups/rg/providers/Microsoft.Network/dnsZones/zone.com";

    #[tokio::test]
    async fn sets_an_a_record() {
        let arm = FakeArm::default();
        dns_zone(&arm, Some(SUBSCRIPTION)).set_record("home", RecordType::A, "1.2.3.4").await.unwrap();
        let [request] = &arm.requests()[..] else { panic!("expected one request") };
        assert_eq!(request.method, Method::Put);
        assert_eq!(request.url, format!("{ENDPOINT}{ZONE_PATH}/A/home?api-version=2018-05-01"));
        assert_eq!(request.authorization, "Bearer token");
        assert_eq!(request.body, json!({"properties": {"TTL": 300, "ARecords": [{"ipv4Address": "1.2.3.4"}]}}));
    }

    #[tokio::test]
    async fn sets_an_aaaa_record() {
        let arm = FakeArm::default();
        dns_zone(&arm, Some(SUBSCRIPTION)).set_record("home", RecordType::Aaaa, "2001:db8::1").await.unwrap();
        let [request] = &arm.requests()[..] else { panic!("expected one request") };
        assert_eq!(request.url, format!("{ENDPOINT}{ZONE_PATH}/AAAA/home?api-version=2018-05-01"));
        assert_eq!(request.body, json!({"properties": {"TTL": 300, "AAAARecords": [{"ipv6Address": "2001:db8::1"}]}}));
    }

    #[tokio::test]
    async fn record_names_cannot_escape_their_path_segment() {
        let arm = FakeArm::default();
        dns_zone(&arm, Some(SUBSCRIPTION)).set_record("a/b ?c\n", RecordType::A, "1.2.3.4").await.unwrap();
        assert_eq!(arm.requests()[0].url, format!("{ENDPOINT}{ZONE_PATH}/A/a%2Fb%20%3Fc%0A?api-version=2018-05-01"));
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
        assert_eq!(request.url, format!("{ENDPOINT}/subscriptions?api-version=2016-06-01"));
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
}
