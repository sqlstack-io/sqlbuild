//! Replicas share a deterministic observation key, so each alert incident is recorded once.

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::platform::types::PlatformEvent;
use crate::store_recall::main::append_control_events::append_control_events;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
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
    observations: Vec<dagnet_server::events::types::Observation<PlatformEvent, Episode>>,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, events) =
        dagnet_server::events::main::prepare_observations::prepare_observations(
            transaction,
            installation_id,
            observations,
        )
        .await?;
    let Some(invocation_id) = events.first().map(|event| event.invocation_id.clone()) else {
        return Ok(transaction);
    };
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
