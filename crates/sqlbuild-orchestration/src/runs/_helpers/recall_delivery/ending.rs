//! The ending the server reports for a finished run's worker invocation whose own ending never reached it.

use chrono::{DateTime, SecondsFormat, Utc};
use dagnet_core::digest::main::sha256_hex::sha256_hex;
use serde_json::{Map, Value};
use sqlbuild_recall::records::constants::SCHEDULER_INVOCATION_PREFIX;

use crate::runs::constants::NAMESPACED_ID_HEX;
use dagnet_server::runs::constants::{RUN_PROCESS_SIGNALLED_EVENT, RUN_TERMINATED_EVENT};
use dagnet_server::runs::models::RunReasonCode;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

/// The worker's own ending events, of which a reported ending stands in for either.
const ENDINGS: &str = "'invocation_completed','invocation_failed'";
/// The scheduler's record that the run's worker was lost while it ran, after which its invocation stays unended.
const LOST: &str = "run_worker_lost";
/// The signal that stops a worker at once, leaving its invocation unended.
const KILL: &str = "kill";
/// The reported ending's place in its invocation: after every event a worker can write, and exact in any JSON reader, so when the worker's own ending also reaches a store, the views rank the server's outcome last and read it.
const REPORTED_SEQUENCE: i64 = (1 << 53) - 1;

/// The ending event of `invocation_id`, a worker invocation of a finished run, as the server reports it: none when the invocation never started, the worker's own ending is stored, the run has not ended, its worker was killed or lost, or its status has no ending. It sorts after every event the worker can write, so the server's outcome is read even when the worker's own ending reaches the store later, carries the producer version of its stored events and ends when the run did, measured from the invocation's start, with the outcome of the run's final status; a cancelled run reads failed, as the worker's own ending does when its statements are cancelled before SIGTERM. The scheduler produces it, so readers see it was reported by the server.
pub(in crate::runs) async fn reported_ending(
    transaction: ControlTransaction,
    invocation_id: &str,
    postgres: bool,
) -> Result<(ControlTransaction, Option<Row>), ControlError> {
    let Some(claim) = invocation_id
        .strip_prefix("worker/")
        .and_then(|rest| rest.split('/').next())
    else {
        return Ok((transaction, None));
    };
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT CAST(r.run_id AS TEXT) AS run_id, r.status, r.ended_at, \
             (SELECT MIN(o.occurred_at) FROM recall_events o WHERE o.invocation_id=$2 AND o.event_type='invocation_started') AS started_at, \
             (SELECT MIN(o.producer_version) FROM recall_events o WHERE o.invocation_id=$2) AS producer_version \
             FROM recall_events e JOIN {{prefix}}runs r ON CAST(r.run_id AS TEXT)=e.run_id \
             WHERE e.event_type='run_claimed' AND e.producer='scheduler' AND e.event_id=$1 \
             AND r.ended_at IS NOT NULL \
             AND EXISTS (SELECT 1 FROM recall_events s WHERE s.invocation_id=$2 AND s.event_type='invocation_started') \
             AND NOT EXISTS (SELECT 1 FROM recall_events w WHERE w.invocation_id=$2 AND w.event_type IN ({ENDINGS})) \
             LIMIT 1"
        ),
        vec![
            Parameter::Text(claim.to_owned()),
            Parameter::Text(invocation_id.to_owned()),
        ],
    )
    .await?;
    let Some(run) = rows.into_iter().next() else {
        return Ok((transaction, None));
    };
    let (Some(run_id), Some(ended_at), Some(ending)) = (
        run.get("run_id").and_then(Value::as_str).map(str::to_owned),
        timestamp(run.get("ended_at"))?,
        run.get("status")
            .and_then(Value::as_str)
            .and_then(ending_event),
    ) else {
        return Ok((transaction, None));
    };
    let (transaction, killed) = killed(transaction, (&run_id, claim)).await?;
    if killed {
        return Ok((transaction, None));
    }
    let duration_ms: Option<f64> = timestamp(run.get("started_at"))?
        .map(|started| (ended_at - started).num_milliseconds().max(0) as f64);
    let mut row: Row = ending_row(
        (invocation_id, ending, REPORTED_SEQUENCE),
        (ended_at, duration_ms),
        postgres,
    );
    row.insert(
        "producer_version".to_owned(),
        run.get("producer_version").cloned().unwrap_or(Value::Null),
    );
    Ok((transaction, Some(row)))
}

/// The worker ending event a run's final `status` stands for, with its severity; a blocked group member's worker ended failed. Statuses no worker ends with have none.
fn ending_event(status: &str) -> Option<(&'static str, &'static str)> {
    match status {
        "success" | "warn" => Some(("invocation_completed", "info")),
        "failed" | "cancelled" | "blocked" => Some(("invocation_failed", "error")),
        _ => None,
    }
}

/// Whether the scheduler recorded that the run's worker under `claim` was lost, sent SIGKILL, or ended the run because it lost the worker, as it does for a worker lost before the run started; a lost worker's change names its claim as the worker, and its request may name it too.
async fn killed(
    transaction: ControlTransaction,
    (run_id, claim): (&str, &str),
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT event_type, payload FROM recall_events WHERE invocation_id=$1 \
         AND producer='scheduler' AND event_type IN ($2, $3, $4)",
        vec![
            Parameter::Text(format!("{SCHEDULER_INVOCATION_PREFIX}{run_id}")),
            Parameter::Text(LOST.to_owned()),
            Parameter::Text(RUN_PROCESS_SIGNALLED_EVENT.to_owned()),
            Parameter::Text(RUN_TERMINATED_EVENT.to_owned()),
        ],
    )
    .await?;
    Ok((
        transaction,
        rows.iter().any(|row| {
            let payload: Value = match row.get("payload") {
                Some(Value::String(text)) => serde_json::from_str(text).unwrap_or(Value::Null),
                Some(other) => other.clone(),
                None => Value::Null,
            };
            let change: &Value = &payload["change"];
            (change["claim_id"].as_str() == Some(claim)
                || change["change"]["worker_id"].as_str() == Some(claim))
                && (row.get("event_type").and_then(Value::as_str) == Some(LOST)
                    || change["change"]["signal"].as_str() == Some(KILL)
                    || serde_json::from_value::<RunReasonCode>(
                        change["change"]["reason_code"].clone(),
                    )
                    .is_ok_and(|code| code == RunReasonCode::RunProcessLost))
        }),
    ))
}

/// The ending as a stored event row; its ID is the invocation's own, so a page read again holds the same row.
fn ending_row(
    (invocation_id, (event_type, severity), sequence): (&str, (&str, &str), i64),
    (ended_at, duration_ms): (DateTime<Utc>, Option<f64>),
    postgres: bool,
) -> Row {
    let event_id: String = sha256_hex(
        serde_json::json!([invocation_id, "reported_ending"])
            .to_string()
            .as_bytes(),
    )[..NAMESPACED_ID_HEX]
        .to_owned();
    let mut payload: Map<String, Value> = Map::new();
    if let Some(duration) = duration_ms {
        payload.insert("duration_ms".to_owned(), Value::from(duration));
    }
    let payload: Value = if postgres {
        Value::Object(payload)
    } else {
        Value::String(Value::Object(payload).to_string())
    };
    Row::from([
        ("event_id".to_owned(), Value::from(event_id)),
        ("invocation_sequence".to_owned(), Value::from(sequence)),
        (
            "occurred_at".to_owned(),
            Value::from(ended_at.to_rfc3339_opts(SecondsFormat::Micros, true)),
        ),
        ("event_type".to_owned(), Value::from(event_type)),
        ("event_kind".to_owned(), Value::from("invocation")),
        ("severity".to_owned(), Value::from(severity)),
        ("producer".to_owned(), Value::from("scheduler")),
        ("event_schema_version".to_owned(), Value::from(2)),
        (
            "duration_ms".to_owned(),
            duration_ms.map_or(Value::Null, Value::from),
        ),
        ("payload".to_owned(), payload),
    ])
}

/// A stored timestamp, as PostgreSQL returns it or SQLite stores its RFC 3339 text; none when it is null, and a schema error when it is not a timestamp.
fn timestamp(value: Option<&Value>) -> Result<Option<DateTime<Utc>>, ControlError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(stored) => serde_json::from_value(stored.clone())
            .map(Some)
            .map_err(|error| ControlError::Schema(format!("stored Recall timestamp: {error}"))),
    }
}
