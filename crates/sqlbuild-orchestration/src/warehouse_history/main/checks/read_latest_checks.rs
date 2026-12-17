//! The newest result of every check in the target, with its recent outcomes, read in the caller's transaction after its authorization.

use uuid::Uuid;

use crate::store::errors::ControlError;
use crate::store::models::ControlTransaction;
use crate::warehouse_history::_helpers::checks::{latest_results, recent_outcomes};
use crate::warehouse_history::constants::RECENT_CHECK_OUTCOMES;
use crate::warehouse_history::models::CheckResult;

pub(crate) async fn read_latest_checks(
    transaction: ControlTransaction,
    scope: (Uuid, &str),
) -> Result<(ControlTransaction, Vec<CheckResult>), ControlError> {
    let (transaction, rows) = latest_results(transaction, scope).await?;
    let (transaction, mut recent) =
        recent_outcomes(transaction, scope, RECENT_CHECK_OUTCOMES).await?;
    Ok((
        transaction,
        rows.into_iter()
            .map(|row| CheckResult {
                recent_outcomes: Some(recent.remove(&row.record.binding_key).unwrap_or_default()),
                ..CheckResult::new(row.event_id, row.record, row.ignored)
            })
            .collect(),
    ))
}
