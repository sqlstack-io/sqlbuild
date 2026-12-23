//! Read sensor state and publish definition and cursor batches at the same snapshot boundary.
use std::collections::BTreeMap;

use serde_json::{Value, json};
use uuid::Uuid;

use crate::sensors::types::SensorEvaluationFact;
use dagnet_server::changes::models::Change;
use dagnet_server::platform::models::SnapshotRecord;
use dagnet_server::sensors::models::{AbandonReason, SensorEvaluationOutcome};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;
use dagnet_store::store::models::Parameter;
use dagnet_store::store::types::Row;

pub(crate) async fn previous_sensors(
    mut transaction: ControlTransaction,
    snapshot: &SnapshotRecord,
) -> Result<(ControlTransaction, BTreeMap<String, Row>, i64), ControlError> {
    let rows;
    (transaction, rows) = query(
        transaction,
        "SELECT t.trigger_id, s.status, s.status_override, t.definition_json, s.cursor_json \
         FROM sqb_triggers t JOIN sqb_trigger_state s ON s.trigger_id=t.trigger_id \
         WHERE t.location_id=$1 AND t.target=$2 AND t.kind='sensor'",
        vec![
            Parameter::Id(snapshot.location_id),
            Parameter::Text(snapshot.target.clone()),
        ],
    )
    .await?;
    let previous: BTreeMap<_, _> = rows
        .into_iter()
        .filter_map(|row| Some((row["trigger_id"].as_str()?.to_owned(), row)))
        .collect();
    let latest;
    (transaction, latest) = query(
        transaction,
        "SELECT COALESCE(MAX(storage_id),0) AS newest FROM recall_events",
        vec![],
    )
    .await?;
    let newest = latest[0]["newest"].as_i64().unwrap_or_default();
    Ok((transaction, previous, newest))
}

pub(crate) async fn write_sensors(
    mut transaction: ControlTransaction,
    snapshot: &SnapshotRecord,
    (sensors, states): (Vec<Value>, Vec<Value>),
) -> Result<ControlTransaction, ControlError> {
    let sensor_rows = transaction.json_rows(
        "$4",
        &[
            ("trigger_id", "uuid"),
            ("name", "text"),
            ("definition_json", "jsonb"),
        ],
    );
    for sensors in ControlTransaction::json_chunks(sensors) {
        (transaction, _) = query(transaction, &format!("INSERT INTO sqb_triggers (trigger_id,location_id,target,kind,name,job_key,definition_json,snapshot_id) \
        SELECT j.trigger_id,$1,$2,'sensor',j.name,NULL,j.definition_json,$3 FROM {sensor_rows} WHERE true ON CONFLICT (trigger_id) DO UPDATE \
        SET job_key=NULL,definition_json=excluded.definition_json,snapshot_id=excluded.snapshot_id,removed_in_snapshot_id=NULL"),
        vec![Parameter::Id(snapshot.location_id), Parameter::Text(snapshot.target.clone()), Parameter::Id(snapshot.snapshot_id), Parameter::Json(Value::Array(sensors))]).await?;
    }
    let state_rows = transaction.json_rows(
        "$2",
        &[
            ("trigger_id", "uuid"),
            ("status", "text"),
            ("cursor_json", "jsonb"),
        ],
    );
    for states in ControlTransaction::json_chunks(states) {
        (transaction, _) = query(transaction, &format!("INSERT INTO sqb_trigger_state (trigger_id,status,started_at,next_due_at,cursor_json) \
        SELECT j.trigger_id,j.status,$1,$1,j.cursor_json FROM {state_rows} WHERE true ON CONFLICT (trigger_id) DO UPDATE SET \
        status=COALESCE(sqb_trigger_state.status_override,excluded.status),next_due_at=excluded.next_due_at, \
        cursor_json=COALESCE(excluded.cursor_json,sqb_trigger_state.cursor_json)"),
        vec![Parameter::Time(snapshot.published_at), Parameter::Json(Value::Array(states))]).await?;
    }
    Ok(transaction)
}

/// Only the latest request can still be in flight. As in `last_attempt`, an older undecodable fact is not an open request.
pub(crate) async fn abandon_skipped(
    mut transaction: ControlTransaction,
    skipped: Vec<Value>,
) -> Result<ControlTransaction, ControlError> {
    let triggers = transaction.json_rows("$1", &[("trigger_id", "uuid")]);
    let mut facts: Vec<Value> = Vec::new();
    for chunk in ControlTransaction::json_chunks(skipped) {
        let rows;
        (transaction, rows) = query(transaction, &format!("SELECT e.fact_json FROM {triggers} JOIN sqb_sensor_evaluation_events e \
            ON e.trigger_id=j.trigger_id AND e.phase='requested' AND e.evaluation_id=(SELECT r.evaluation_id FROM sqb_sensor_evaluation_events r \
            WHERE r.trigger_id=j.trigger_id AND r.phase='requested' ORDER BY r.occurred_at DESC, r.evaluation_id DESC LIMIT 1) \
            WHERE NOT EXISTS (SELECT 1 FROM sqb_sensor_evaluation_events t WHERE t.evaluation_id=e.evaluation_id AND t.phase<>'requested')"), vec![Parameter::Json(Value::Array(chunk))]).await?;
        for row in rows {
            let Ok(mut fact) =
                serde_json::from_value::<SensorEvaluationFact>(row["fact_json"].clone())
            else {
                continue;
            };
            fact.outcome = SensorEvaluationOutcome::Abandoned {
                reason: AbandonReason::Skipped,
            };
            let phase = fact.outcome.phase();
            let request = &fact.request;
            transaction
                .changes
                .insert(Change::Trigger(request.trigger_id));
            facts.push(json!({"event_id":Uuid::new_v5(&request.evaluation_id,phase.as_bytes()),"evaluation_id":request.evaluation_id,
                "trigger_id":request.trigger_id,"phase":phase,"subject":request.event.as_ref().map(|event|event.id()),"fact":transaction.json_cell(Parameter::Json(json!(fact)))}));
        }
    }
    let source = transaction.json_rows(
        "$1",
        &[
            ("event_id", "uuid"),
            ("evaluation_id", "uuid"),
            ("trigger_id", "uuid"),
            ("phase", "text"),
            ("subject", "text"),
            ("fact", "jsonb"),
        ],
    );
    let now = transaction.now;
    for chunk in ControlTransaction::json_chunks(facts) {
        (transaction, _) = query(transaction, &format!("INSERT INTO sqb_sensor_evaluation_events (event_id,evaluation_id,trigger_id,phase,occurred_at,fact_json,subject_event_id) \
            SELECT j.event_id,j.evaluation_id,j.trigger_id,j.phase,$2,j.fact,j.subject FROM {source}"), vec![Parameter::Json(Value::Array(chunk)),Parameter::Time(now)]).await?;
    }
    Ok(transaction)
}
