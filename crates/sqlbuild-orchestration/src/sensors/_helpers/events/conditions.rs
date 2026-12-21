//! Each condition reads its matching events a bounded page at a time, forward for ticks or back for a person's look.

use crate::platform::main::health::record_skipped_event::record_skipped_event;
use crate::sensors::_helpers::events::nodes::{scan_check_events, scan_node_events};
use crate::sensors::_helpers::events::platform::scan_platform_events;
use crate::sensors::_helpers::events::runs::scan_run_events;
use crate::sensors::_helpers::events::sources::{
    next_source_event, pending_source_events, recent_source_events,
};

use crate::sensors::models::{RunWatch, SensorCondition, SensorEvent};
use crate::sensors::types::NextEvent;
use crate::sensors::types::Scanned;
use dagnet_server::sensors::models::Direction;
use dagnet_server::sensors::models::{EventScope, SensorCursor};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// The oldest event after `cursor` the sensor has not handled; a watched one that can't be read is passed over and recorded as a problem, so the tick writes.
pub(crate) async fn next_event(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    (condition, cursor): (&SensorCondition, &SensorCursor),
) -> Result<(ControlTransaction, NextEvent), ControlError> {
    if matches!(
        condition,
        SensorCondition::SourceNewData { .. } | SensorCondition::SourceStale { .. }
    ) {
        return next_source_event(transaction, scope, (condition, cursor)).await;
    }
    let (mut transaction, mut scanned) = scan(
        transaction,
        scope,
        condition,
        (Direction::After(cursor.event_storage_id), 1),
    )
    .await?;
    for row in std::mem::take(&mut scanned.unreadable) {
        transaction = record_skipped_event(transaction, row).await?;
    }
    Ok((transaction, scanned.next_event(cursor)))
}

/// How many events after `cursor` the sensor hasn't handled, counted up to `limit`, and whether more may follow; a read stops after `BACKLOG_PAGES` pages.
pub(crate) async fn pending_events(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    (condition, cursor, limit): (&SensorCondition, &SensorCursor, usize),
) -> Result<(ControlTransaction, (usize, bool)), ControlError> {
    if matches!(
        condition,
        SensorCondition::SourceNewData { .. } | SensorCondition::SourceStale { .. }
    ) {
        return pending_source_events(transaction, scope, (condition, limit)).await;
    }
    dagnet_server::sensors::main::pending_events::pending_events(
        transaction,
        (cursor.event_storage_id, limit),
        |tx, page| scan(tx, scope, condition, page),
    )
    .await
}

/// Up to `limit` of the newest events matching `condition`, newest first, whether or not the sensor handled them.
pub(crate) async fn recent_events(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    (condition, limit): (&SensorCondition, usize),
) -> Result<(ControlTransaction, Vec<SensorEvent>), ControlError> {
    if matches!(
        condition,
        SensorCondition::SourceNewData { .. } | SensorCondition::SourceStale { .. }
    ) {
        return recent_source_events(transaction, scope, (condition, limit)).await;
    }
    dagnet_server::sensors::main::recent_events::recent_events(transaction, limit, |tx, page| {
        scan(tx, scope, condition, page)
    })
    .await
}

/// One page of a storage-ordered condition's matching events, at most `limit`.
async fn scan(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    condition: &SensorCondition,
    page: (Direction, usize),
) -> Result<(ControlTransaction, Scanned), ControlError> {
    match condition {
        SensorCondition::PlatformEvent { kinds } => {
            scan_platform_events(transaction, page, kinds).await
        }
        SensorCondition::NodeEvent { selection, kinds } => {
            scan_node_events(transaction, scope, page, (selection, kinds)).await
        }
        SensorCondition::CheckEvent { selection, kinds } => {
            scan_check_events(transaction, scope, page, (selection, kinds)).await
        }
        SensorCondition::RunEvent {
            job_key,
            kinds,
            executed_successfully,
            scopes,
        } => {
            scan_run_events(
                transaction,
                scope,
                page,
                RunWatch {
                    job_key,
                    kinds,
                    executed_successfully: executed_successfully.as_ref(),
                    scopes: scopes.as_ref(),
                },
            )
            .await
        }
        SensorCondition::SourceNewData { .. } | SensorCondition::SourceStale { .. } => Err(
            ControlError::Invalid("source conditions have no storage order".into()),
        ),
    }
}

/// The UI page of `run_id`, when the server knows the address people reach it at.
pub(crate) fn run_url(origin: Option<&str>, run_id: uuid::Uuid) -> Option<String> {
    origin.map(|origin| format!("{}/runs/{run_id}", origin.trim_end_matches('/')))
}
