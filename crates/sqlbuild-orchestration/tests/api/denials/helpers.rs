//! Masked denial responses, person requests, and the audit detail behind them.

use reqwest::header;
use serde_json::{Value, json};
use uuid::Uuid;

use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// Status, the headers that could tell cases apart with the per-request `x-request-id` masked, and the body with its decision ID masked.
pub(crate) async fn masked(response: reqwest::Response) -> (Value, Uuid) {
    let status = response.status().as_u16();
    let request_id: String = response.headers()["x-request-id"]
        .to_str()
        .expect("request ID")
        .to_owned();
    let headers: Vec<(String, String)> = response
        .headers()
        .iter()
        .filter(|(name, _)| *name != header::DATE)
        .map(|(name, value)| {
            let value = value
                .to_str()
                .unwrap_or("")
                .replace(&request_id, "<request>");
            (name.to_string(), value)
        })
        .collect();
    let text = response.text().await.expect("denial body");
    let body: Value = serde_json::from_str(&text).expect("JSON denial");
    let decision: Uuid = serde_json::from_value(body["decision_id"].clone()).expect("decision ID");
    // A run denial echoes the run its path addressed, so forbidden and unknown runs differ only in that ID.
    let mut text = text
        .replace(&decision.to_string(), "<decision>")
        .replace(&request_id, "<request>");
    if let Some(run_id) = body["run_id"].as_str() {
        text = text.replace(run_id, "<run>");
    }
    (
        json!({"status": status, "headers": headers, "body": text}),
        decision,
    )
}

pub(crate) async fn audited_scope(store: &ControlStore, decision: Uuid) -> Value {
    let transaction = begin(store, TransactionMode::Read).await.expect("audit");
    let (transaction, rows) = query(
        transaction,
        "SELECT scope_json, after_json FROM sqb_security_audit WHERE action='authorization.denied'",
        vec![],
    )
    .await
    .expect("denials");
    commit(transaction).await.expect("close audit");
    rows.into_iter()
        .find(|row| row["after_json"]["decision_id"] == json!(decision))
        .map(|row| json!([row["scope_json"]["nodes"], row["after_json"]["reason"]]))
        .unwrap_or(Value::Null)
}

/// A person's browser request with session cookie, origin and CSRF proof.
pub(crate) async fn person_send(
    client: &reqwest::Client,
    (url, session, csrf): (&str, &str, &str),
    body: Option<Value>,
) -> reqwest::Response {
    let request = body.map_or_else(|| client.get(url), |body| client.post(url).json(&body));
    request
        .header(header::HOST, "control.example.com")
        .header(header::ORIGIN, "https://control.example.com")
        .header(header::COOKIE, format!("__Host-sqb-session={session}"))
        .header("x-sqb-csrf", csrf)
        .send()
        .await
        .expect("person request")
}

/// A job request body for a location and job key.
pub(crate) fn job(location_id: Uuid, job_key: &str) -> Value {
    json!({"run_id": Uuid::now_v7(), "location_id": location_id, "target": "development",
        "job_key": job_key, "reason": "Refresh orders", "priority": 0})
}

/// A trigger change body of the given kind.
pub(crate) fn trigger(trigger_id: Uuid, change: &str) -> Value {
    json!({"event_id": Uuid::now_v7(), "trigger_id": trigger_id, "actor": "",
        "reason": "Hold orders", "change": {"kind": change}})
}
