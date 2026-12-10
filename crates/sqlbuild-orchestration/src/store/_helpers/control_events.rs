//! Sequence control-plane facts as Recall events for one invocation.

use chrono::SecondsFormat;
use serde_json::{Map, Value, json};
use sqlbuild_recall::records::main::event_object_row::event_object_row;
use sqlbuild_recall::records::models::{RecallRow, RowEnvelope};

use crate::releases::main::release_version::release_version;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlEvent, ControlTransaction, Parameter};

/// The invocation's next sequence number and when it started, if it has events.
pub(crate) async fn next_sequence(
    transaction: ControlTransaction,
    invocation_id: &str,
) -> Result<(ControlTransaction, i64, Option<String>), ControlError> {
    let (transaction, rows) = query(transaction,
        "SELECT invocation_sequence AS last_sequence, invocation_started_at AS started_at FROM recall_events \
         WHERE invocation_id=$1 ORDER BY invocation_sequence DESC LIMIT 1",
        vec![Parameter::Text(invocation_id.to_owned())]).await?;
    let previous = rows.first();
    let sequence = previous
        .and_then(|row| row.get("last_sequence"))
        .and_then(Value::as_i64)
        .map_or(Some(0), |value| value.checked_add(1))
        .ok_or_else(|| ControlError::Invalid("run event sequence is exhausted".into()))?;
    let started_at = previous
        .and_then(|row| row.get("started_at"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok((transaction, sequence, started_at))
}

/// `event` as the Recall row stored at `sequence` of an invocation that started at `started_at`, or at the event when it is the first.
pub(crate) fn event_row(
    event: ControlEvent<'_>,
    (sequence, started_at): (i64, Option<&str>),
) -> Result<RecallRow, ControlError> {
    let timestamp = event
        .occurred_at
        .to_rfc3339_opts(SecondsFormat::Micros, true);
    let envelope = RowEnvelope {
        invocation_id: event.invocation_id,
        invocation_started_at: started_at.unwrap_or(&timestamp).into(),
        producer_version: release_version().unwrap_or("unknown").into(),
    };
    let object = Map::from_iter([
        ("event_id".into(), json!(event.event_id)),
        ("event_type".into(), json!(event.event_type)),
        ("schema_version".into(), json!(1)),
        ("occurred_at".into(), json!(timestamp)),
        ("producer".into(), json!(event.producer)),
        ("invocation_sequence".into(), json!(sequence)),
        ("run_id".into(), json!(event.run_id)),
        ("payload".into(), event.payload),
    ]);
    event_object_row(&envelope, &object).map_err(|error| ControlError::Invalid(error.to_string()))
}
