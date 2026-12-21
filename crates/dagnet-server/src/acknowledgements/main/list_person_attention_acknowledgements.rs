//! A condition's acknowledgement is its latest acknowledgement event, projected from the audit log.

use uuid::Uuid;

use crate::acknowledgements::_helpers::latest_events::latest_acknowledgements;
use crate::acknowledgements::constants::ATTENTION_EVENTS;
use crate::acknowledgements::models::{
    AcknowledgementListing, AttentionAcknowledgement, AttentionAcknowledgements, AttentionSnooze,
};
use crate::api::models::DefaultRole;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// Conditions acknowledged within two snoozes, lapsed ones included with their `until`.
pub async fn list_person_attention_acknowledgements<
    A: crate::acknowledgements::types::AcknowledgementHost,
>(
    store: &ControlStore,
    person: (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
    (default_role, snooze): (DefaultRole, AttentionSnooze),
) -> Result<AttentionAcknowledgements, ControlError>
where
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    let listing = AcknowledgementListing {
        location_id,
        target,
        default_role,
        events: &ATTENTION_EVENTS,
        window: snooze.listing_window(),
    };
    let acknowledgements: Vec<AttentionAcknowledgement> =
        latest_acknowledgements::<A>(store, person, listing)
            .await?
            .into_iter()
            .map(|ack| AttentionAcknowledgement {
                event_id: ack.event_id,
                shape: ack.scope["shape"].clone(),
                key: ack.subject,
                acknowledged_by: ack.acknowledged_by,
                acknowledged_at: ack.acknowledged_at,
                until: snooze.until(ack.acknowledged_at),
            })
            .collect();
    Ok(AttentionAcknowledgements {
        snooze_seconds: snooze.seconds(),
        acknowledgements,
    })
}
