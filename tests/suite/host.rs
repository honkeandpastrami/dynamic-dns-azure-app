use std::sync::Arc;

use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use ddns::host::router;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::fake_arm::{FakeArm, app};

async fn call(function: &str, payload: String) -> (StatusCode, Value) {
    let request = Request::post(format!("/{function}"))
        .header("Content-Type", "application/json; charset=utf-8")
        .body(Body::from(payload))
        .unwrap();
    let response = router(Arc::new(app(&FakeArm::default()))).oneshot(request).await.unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or_default())
}

/// The JSON that Functions host 4.1056 sends.
fn payload(query: &Value, body: &str) -> String {
    json!({
        "Data": {"req": {
            "Url": "https://localhost/api/update",
            "Method": "POST",
            "Query": query,
            "Headers": {"Host": ["localhost"], "X-Forwarded-For": ["203.0.113.7:51234"]},
            "Params": {},
            "Identities": [],
            "Body": body,
        }},
        "Metadata": {"sys": {"MethodName": "update"}},
    })
    .to_string()
}

#[tokio::test]
async fn update_answers_with_the_response_and_the_log_lines() {
    let (status, answer) = call("update", payload(&json!({"domain": "home", "verbose": "true"}), "")).await;
    assert_eq!(status, StatusCode::OK);
    let response = &answer["Outputs"]["res"];
    assert_eq!(response["statusCode"], 200);
    assert_eq!(response["headers"]["Content-Type"], "text/plain; charset=utf-8");
    assert_eq!(response["body"], "Updated A record for home to 203.0.113.7\nOK");
    assert!(answer["Logs"].as_array().unwrap().last().unwrap().as_str().unwrap().starts_with("ddns_event {"));
}

#[tokio::test]
async fn large_caller_bodies_are_accepted() {
    let (status, _) = call("update", payload(&json!({"domain": "home"}), &"x".repeat(3 << 20))).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn health_and_ready_answer_json() {
    for function in ["health", "ready"] {
        let (status, answer) = call(function, payload(&json!({}), "")).await;
        assert_eq!(status, StatusCode::OK);
        let response = &answer["Outputs"]["res"];
        assert_eq!(response["statusCode"], 200);
        assert_eq!(response["headers"]["Content-Type"], "application/json");
        let body: Value = serde_json::from_str(response["body"].as_str().unwrap()).unwrap();
        assert_eq!(body["status"], "OK");
    }
}

#[test]
fn host_settings_the_app_depends_on() {
    let host: Value = serde_json::from_str(include_str!("../../function/host.json")).unwrap();
    // A higher level drops successful requests from the App Insights `requests` table.
    assert_eq!(host["logging"]["logLevel"]["Host.Results"], "Information");
    // Proxying overwrites X-Forwarded-For.
    assert_eq!(host["customHandler"]["enableProxyingHttpRequest"], false);
}
