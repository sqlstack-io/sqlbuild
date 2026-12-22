//! Keep the first observation of each episode across pages and replicas.
use crate::events::constants::OBSERVATION_WINDOW_SECONDS;
use crate::events::models::{ControlEvent, PlatformEvent};
use crate::events::types::Observation;
use chrono::{DurationRound, TimeDelta};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use serde::Serialize;
use serde_json::json;
use std::collections::BTreeSet;
use uuid::Uuid;

pub async fn prepare_observations<State: Serialize, Failure: Serialize, Episode: Serialize>(
    transaction: ControlTransaction,
    installation_id: Uuid,
    observations: Vec<Observation<PlatformEvent<State, Failure>, Episode>>,
) -> Result<(ControlTransaction, Vec<ControlEvent<'static>>), ControlError> {
    if observations.is_empty() {
        return Ok((transaction, Vec::new()));
    }
    let occurred_at = transaction
        .now
        .duration_trunc(TimeDelta::seconds(OBSERVATION_WINDOW_SECONDS))
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let invocation_id = format!("platform/{installation_id}/{}", occurred_at.date_naive());
    let mut events: Vec<ControlEvent<'_>> = Vec::new();
    let mut ids: BTreeSet<String> = BTreeSet::new();
    for (event, episode, incident) in observations {
        let occurrence = match event {
            PlatformEvent::Heartbeat { .. } => Some(occurred_at),
            _ => incident,
        };
        let payload = json!({"platform": event});
        let identity = match &episode {
            Some(episode) => serde_json::to_vec(&(occurrence, episode)),
            None => serde_json::to_vec(&(occurrence, &event)),
        }
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
        let event_id = Uuid::new_v5(&installation_id, &identity);
        if ids.insert(event_id.to_string()) {
            events.push(ControlEvent {
                event_id,
                invocation_id: invocation_id.clone(),
                event_type: event.event_type(),
                producer: "platform",
                occurred_at,
                run_id: None,
                payload,
            });
        }
    }
    let source = if transaction.is_postgres() {
        "SELECT jsonb_array_elements_text(CAST($1 AS JSONB))"
    } else {
        "SELECT value FROM json_each($1)"
    };
    let (transaction, previous) = query(
        transaction,
        &format!("SELECT event_id, event_type FROM recall_events WHERE event_id IN ({source})"),
        vec![Parameter::Json(json!(ids))],
    )
    .await?;
    let mut stored: BTreeSet<_> = BTreeSet::new();
    for row in &previous {
        stored.insert((row["event_id"].as_str(), row["event_type"].as_str()));
    }
    events.retain(|event| {
        !stored.contains(&(
            Some(event.event_id.to_string().as_str()),
            Some(event.event_type),
        ))
    });
    Ok((transaction, events))
}
