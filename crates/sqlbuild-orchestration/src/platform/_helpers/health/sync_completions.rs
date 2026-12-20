//! When a location target last completed a full warehouse history sync, kept past the window of recent health reports.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::platform::_helpers::health::first_record::query_first_record;
use crate::platform::models::{LocationHealth, LocationHealthReport};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

#[derive(Deserialize)]
struct Completion {
    completed_at: DateTime<Utc>,
}

/// Records `report`'s receipt as its target's newest completion when it ends a sync that read and delivered everything; other reports change nothing.
pub(crate) async fn record_sync_completion(
    transaction: ControlTransaction,
    location_id: Uuid,
    report: &LocationHealthReport,
) -> Result<ControlTransaction, ControlError> {
    let LocationHealth::WarehouseSync {
        failure: None,
        read_failure: None,
        progress: Some(progress),
        ..
    } = &report.health
    else {
        return Ok(transaction);
    };
    if !progress.completed {
        return Ok(transaction);
    }
    let now = transaction.now;
    let (transaction, _) = query(
        transaction,
        "INSERT INTO sqb_warehouse_sync_completions (location_id,target,completed_at) VALUES ($1,$2,$3) \
         ON CONFLICT (location_id,target) DO UPDATE SET completed_at=excluded.completed_at \
         WHERE sqb_warehouse_sync_completions.completed_at<excluded.completed_at",
        vec![
            Parameter::Id(location_id),
            Parameter::Text(report.target.clone()),
            Parameter::Time(now),
        ],
    )
    .await?;
    Ok(transaction)
}

/// When `target` last completed a full sync, as the server received it; `None` before its first since this was recorded.
pub(crate) async fn sync_completed_at(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
) -> Result<(ControlTransaction, Option<DateTime<Utc>>), ControlError> {
    let (transaction, completion) = query_first_record::<Completion>(
        transaction,
        "SELECT completed_at FROM sqb_warehouse_sync_completions WHERE location_id=$1 AND target=$2",
        vec![
            Parameter::Id(location_id),
            Parameter::Text(target.to_owned()),
        ],
    )
    .await?;
    Ok((transaction, completion.map(|row| row.completed_at)))
}
