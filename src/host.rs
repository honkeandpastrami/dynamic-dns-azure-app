//! The custom handler protocol: the Functions host POSTs each HTTP request as JSON to `/<function name>` and builds the
//! HTTP response from the JSON answer. The host checks function keys.
//!
//! Keep `enableProxyingHttpRequest` off in host.json: it overwrites `X-Forwarded-For`, the caller's address.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    routing::post,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    app::{App, Response},
    request::HttpRequest,
    telemetry::Log,
};

/// Fields are the binding names in function.json.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Invocation {
    data: Data,
}

#[derive(Deserialize)]
struct Data {
    req: HttpRequest,
}

pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/health", post(health))
        .route("/ready", post(ready))
        .route("/update", post(update))
        // The payload includes the caller's body; the host limits its size.
        .layer(DefaultBodyLimit::disable())
        .with_state(app)
}

async fn health(State(app): State<Arc<App>>) -> Json<Value> {
    answer(&app.health(), Log::default())
}

async fn ready(State(app): State<Arc<App>>) -> Json<Value> {
    let mut log = Log::default();
    answer(&app.ready(&mut log).await, log)
}

async fn update(State(app): State<Arc<App>>, Json(invocation): Json<Invocation>) -> Json<Value> {
    let mut log = Log::default();
    answer(&app.update(&invocation.data.req, &mut log).await, log)
}

fn answer(response: &Response, log: Log) -> Json<Value> {
    Json(json!({
        "Outputs": {
            "res": {
                "statusCode": response.status,
                "headers": {"Content-Type": response.content_type},
                "body": response.body,
            },
        },
        "Logs": log.into_lines(),
    }))
}
