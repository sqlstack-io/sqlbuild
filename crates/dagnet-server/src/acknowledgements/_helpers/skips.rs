use crate::acknowledgements::constants::SKIP_DISMISSED;
use crate::acknowledgements::models::{DismissedSkip, ProblemTier, SkippedEvent};
use crate::acknowledgements::types::AcknowledgementHost;
use crate::events::main::newest_events::newest_events;
use crate::events::models::PlatformEvent;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use std::collections::BTreeSet;

/// Include dismissed events so a repeated dismissal can check its scope before returning.
pub(crate) async fn skips_with_dismissals<A: AcknowledgementHost>(
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, Vec<(SkippedEvent, bool)>), ControlError> {
    let (transaction, recorded) = recorded_skips::<A>(transaction).await?;
    let (transaction, dismissed) = dismissed_skips(transaction).await?;
    let events: Vec<(SkippedEvent, bool)> = recorded
        .into_iter()
        .map(|event| {
            let closed = dismissed.contains(&event.storage_id);
            (event, closed)
        })
        .collect();
    Ok((transaction, events))
}

/// Every recorded skip the scan reads, newest first, whether or not it is still open.
async fn recorded_skips<A: AcknowledgementHost>(
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, Vec<SkippedEvent>), ControlError> {
    let (transaction, skips) = newest_events::<PlatformEvent<A::LocationState, A::RunFailure>>(
        transaction,
        "platform_unreadable_event_skipped",
    )
    .await?;
    let mut skipped: Vec<SkippedEvent> = Vec::new();
    for skip in skips {
        if let PlatformEvent::UnreadableEventSkipped {
            storage_id,
            event_id,
            event_type,
            location_id,
            target,
            reason,
        } = skip.payload.platform
        {
            skipped.push(SkippedEvent {
                storage_id,
                event_id,
                event_type,
                location_id,
                location_name: None,
                target,
                skipped_at: skip.occurred_at,
                reason,
                tier: ProblemTier::NeedsAttention,
            });
        }
    }
    Ok((transaction, skipped))
}

/// The stored events whose skip someone dismissed.
async fn dismissed_skips(
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, BTreeSet<i64>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT scope_json FROM {prefix}security_audit WHERE action=$1",
        vec![Parameter::Text(SKIP_DISMISSED.to_owned())],
    )
    .await?;
    let mut dismissed: BTreeSet<i64> = BTreeSet::new();
    for row in rows {
        let scope: DismissedSkip = serde_json::from_value(row["scope_json"].clone())
            .map_err(|error| ControlError::Schema(format!("skipped event dismissal: {error}")))?;
        dismissed.insert(scope.storage_id);
    }
    Ok((transaction, dismissed))
}
