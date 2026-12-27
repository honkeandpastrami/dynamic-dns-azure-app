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

/// Everything except the RFC 3986 unreserved characters.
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
    /// `subscription_id` defaults to the first subscription the identity can see.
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

    /// Looked up on first use, then cached, unless given to `new`.
    pub async fn subscription_id(&self) -> Result<&str> {
        self.subscription_id.get_or_try_init(|| self.find_subscription()).await.map(String::as_str)
    }

    pub async fn check_access(&self) -> Result<()> {
        let url = self.zone_url(&[]).await?;
        self.send(Request::new(url, Method::Get)).await?;
        Ok(())
    }

    /// Replaces the whole record set `name` with `ip`.
    pub async fn set_record(&self, name: &str, record_type: RecordType, ip: &str) -> Result<()> {
        let mut request = Request::new(self.zone_url(&[record_type.name(), name]).await?, Method::Put);
        request.insert_header("content-type", "application/json");
        request.set_json(&record_type.record_set(ip))?;
        self.send(request).await?;
        Ok(())
    }

    /// Returns false if the record set was not found.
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

    /// Any status outside 2xx is an error.
    async fn send(&self, mut request: Request) -> Result<RawResponse> {
        request.insert_header("accept", "application/json");
        self.pipeline.send(&Context::default(), &mut request, None).await
    }
}

fn arm_url(path: &[&str], api_version: &str) -> Result<Url> {
    let path: Vec<_> = path.iter().map(|segment| utf8_percent_encode(segment, SEGMENT).to_string()).collect();
    Ok(Url::parse(&format!("{ENDPOINT}/{}?api-version={api_version}", path.join("/")))?)
}

/// The error kind, message and causes on one line.
pub fn describe(error: &Error) -> String {
    let mut description = format!("{}: {error}", error.kind());
    let mut source = error.source();
    while let Some(cause) = source {
        let _ = write!(description, ": {cause}");
        source = cause.source();
    }
    description
}

/// Up to 3 retries of transport errors and statuses 408, 429, 500, 502, 503 and 504. Retrying stops after 30 s:
/// `functionTimeout` is 1 minute.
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

/// On Azure, the app's system-assigned identity; elsewhere, the `az` or `azd` login.
fn credential(client_options: ClientOptions) -> Result<Arc<dyn TokenCredential>> {
    if env::var_os("IDENTITY_ENDPOINT").is_some() {
        let options = ManagedIdentityCredentialOptions { client_options, ..Default::default() };
        Ok(ManagedIdentityCredential::new(Some(options))?)
    } else {
        Ok(DeveloperToolsCredential::new(None)?)
    }
}
