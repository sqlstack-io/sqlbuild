use chrono::{DateTime, SecondsFormat, Utc};
use dagnet_commands::admin::constants::NO_VALUE;
use serde_json::json;
use sqlbuild_orchestration::platform::models::{LocationWorkOutcome, LocationWorkRecord};
/// One row per fact of a location request, its state derived at `now`.
pub(crate) fn work_rows(record: &LocationWorkRecord, now: DateTime<Utc>) -> Vec<Vec<String>> {
    let request = &record.request_json;
    let state: &str = if record.completed_at.is_some() {
        "completed"
    } else if record.expires_at <= now {
        "expired"
    } else {
        "waiting"
    };
    let outcome: String = record.result_json.as_ref().map_or_else(
        || NO_VALUE.to_owned(),
        |result| match &result.outcome {
            LocationWorkOutcome::Connection { healthy: true } => "connection healthy".to_owned(),
            LocationWorkOutcome::Connection { healthy: false } => "connection failed".to_owned(),
            outcome => kind_text(&json!(outcome)),
        },
    );
    let completed: String = record
        .completed_at
        .map_or_else(|| NO_VALUE.to_owned(), time_text);
    [
        ("request_id", request.request_id.to_string()),
        ("work", kind_text(&json!(request.work))),
        ("location_id", request.location_id.to_string()),
        ("target", request.target.clone()),
        ("state", state.to_owned()),
        ("outcome", outcome),
        ("requested_by", record.requested_by.clone()),
        ("requested_at", time_text(record.requested_at)),
        ("expires_at", time_text(record.expires_at)),
        ("completed_at", completed),
        ("reason", request.reason.clone()),
    ]
    .into_iter()
    .map(|(name, value)| vec![name.to_owned(), value])
    .collect()
}

fn kind_text(value: &serde_json::Value) -> String {
    value["kind"].as_str().unwrap_or(NO_VALUE).to_owned()
}

fn time_text(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Secs, true)
}
