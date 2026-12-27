//! A stand-in for Azure Resource Manager.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use azure_core::{
    Result,
    credentials::{AccessToken, TokenCredential, TokenRequestOptions},
    http::{
        AsyncRawResponse, Body, HttpClient, Method, Request, Transport,
        headers::{AUTHORIZATION, Headers},
    },
    time::{Duration, OffsetDateTime},
};
use serde_json::Value;

use ddns::{
    app::{App, BuildInfo, Zone},
    dns::{DnsZone, client_options},
};

pub const SUBSCRIPTION: &str = "sub";

/// Records requests. Answers with the given statuses and bodies in order, then with 200.
#[derive(Clone, Debug, Default)]
pub struct FakeArm(Arc<Mutex<State>>);

#[derive(Debug, Default)]
struct State {
    answers: VecDeque<(u16, String)>,
    requests: Vec<SentRequest>,
}

#[derive(Clone, Debug)]
pub struct SentRequest {
    pub method: Method,
    pub url: String,
    pub authorization: String,
    pub body: Value,
}

impl FakeArm {
    pub fn new<const N: usize>(answers: [(u16, &str); N]) -> Self {
        let answers = answers.into_iter().map(|(status, body)| (status, body.into())).collect();
        Self(Arc::new(Mutex::new(State { answers, requests: Vec::new() })))
    }

    pub fn requests(&self) -> Vec<SentRequest> {
        self.0.lock().unwrap().requests.clone()
    }
}

#[async_trait]
impl HttpClient for FakeArm {
    async fn execute_request(&self, request: &Request) -> Result<AsyncRawResponse> {
        let Body::Bytes(body) = request.body() else { panic!("unexpected streaming body") };
        let mut state = self.0.lock().unwrap();
        state.requests.push(SentRequest {
            method: request.method(),
            url: request.url().to_string(),
            authorization: request.headers().get_str(&AUTHORIZATION).unwrap_or_default().into(),
            body: serde_json::from_slice(body).unwrap_or_default(),
        });
        let (status, body) = state.answers.pop_front().unwrap_or((200, String::new()));
        Ok(AsyncRawResponse::from_bytes(status.into(), Headers::new(), body))
    }
}

#[derive(Debug)]
struct FakeCredential;

#[async_trait]
impl TokenCredential for FakeCredential {
    async fn get_token(&self, _: &[&str], _: Option<TokenRequestOptions<'_>>) -> Result<AccessToken> {
        Ok(AccessToken::new("token", OffsetDateTime::now_utc() + Duration::hours(1)))
    }
}

pub fn dns_zone(arm: &FakeArm, subscription_id: Option<&str>) -> DnsZone {
    let mut options = client_options();
    options.transport = Some(Transport::new(Arc::new(arm.clone())));
    DnsZone::with_client("rg", "zone.com", subscription_id.map(str::to_owned), Arc::new(FakeCredential), options)
}

pub fn app_with(client: DnsZone) -> App {
    App::new(Some(Zone { name: "zone.com".into(), client: Ok(client) }), BuildInfo::default())
}

pub fn app(arm: &FakeArm) -> App {
    app_with(dns_zone(arm, Some(SUBSCRIPTION)))
}
