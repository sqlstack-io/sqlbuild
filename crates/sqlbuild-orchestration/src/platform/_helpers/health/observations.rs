//! Replicas share a deterministic observation key, so each alert incident is recorded once.

use std::collections::BTreeSet;

use chrono::{DateTime, DurationRound, TimeDelta, Utc};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::platform::constants::OBSERVATION_WINDOW_SECONDS;
use crate::platform::models::PlatformEvent;
use crate::store_recall::main::append_control_events::append_control_events;
use crate::store_recall::models::ControlEvent;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store_notes::models::SessionCutOff;

/// A heartbeat is one fact per 30-second window; an alert is one fact per payload and `incident`.
pub(crate) async fn observe(
    transaction: ControlTransaction,
    installation_id: Uuid,
    (event, incident): (PlatformEvent, Option<DateTime<Utc>>),
) -> Result<ControlTransaction, ControlError> {
    observe_episode(
        transaction,
        installation_id,
        (event, None::<PlatformEvent>, incident),
    )
    .await
}

/// `observe`, with `episode` in place of the payload as the alert's identity, so the episode's first payload stays.
pub(crate) async fn observe_episode<Episode: Serialize>(
    transaction: ControlTransaction,
    installation_id: Uuid,
    (event, episode, incident): (PlatformEvent, Option<Episode>, Option<DateTime<Utc>>),
) -> Result<ControlTransaction, ControlError> {
    observe_batch(
        transaction,
        installation_id,
        vec![(event, episode, incident)],
    )
    .await
}

/// A page of alerts shares one daily invocation. Keep the first report of each episode across pages and replicas.
pub(crate) async fn observe_batch<Episode: Serialize>(
    transaction: ControlTransaction,
    installation_id: Uuid,
    observations: Vec<(PlatformEvent, Option<Episode>, Option<DateTime<Utc>>)>,
) -> Result<ControlTransaction, ControlError> {
    if observations.is_empty() {
        return Ok(transaction);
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
    let (transaction, _) = append_control_events(transaction, (&invocation_id, events)).await?;
    Ok(transaction)
}
pub(crate) fn observe_cut_off(
    transaction: ControlTransaction,
    installation_id: Uuid,
    cut_off: &SessionCutOff,
) -> impl Future<Output = Result<ControlTransaction, ControlError>> + use<> {
    observe(
        transaction,
        installation_id,
        (
            PlatformEvent::ControlSessionCutOff {
                idle: cut_off.idle,
                cut_at: cut_off.at,
                error: cut_off.error.clone(),
            },
            Some(cut_off.at),
        ),
    )
}
