use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use uuid::Uuid;

use crate::runs::constants::RETRY_ACTOR;
/// Count earlier attempts in the same group, excluding cancellations before start. None means the policy is spent.
pub async fn member_retry_budget(
    transaction: ControlTransaction,
    parent_id: Uuid,
    job: Option<&str>,
    retries: u8,
) -> Result<(ControlTransaction, Option<u8>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT COUNT(*) AS used FROM {prefix}runs r WHERE r.parent_run_id=$1 AND r.job_key=$2 AND r.requested_by=$3 \
         AND NOT (r.status='cancelled' AND r.started_at IS NULL) \
         AND EXISTS (SELECT 1 FROM {prefix}runs a WHERE a.run_id=r.rerun_of_run_id AND a.parent_run_id=$1)",
        vec![
            Parameter::Id(parent_id),
            Parameter::OptionalText(job.map(str::to_owned)),
            Parameter::Text(RETRY_ACTOR.into()),
        ],
    )
    .await?;
    let used = rows
        .first()
        .and_then(|row| row["used"].as_i64())
        .unwrap_or_default();
    if used >= i64::from(retries) {
        return Ok((transaction, None));
    }
    let used = u8::try_from(used).map_err(|error| ControlError::Invalid(error.to_string()))?;
    Ok((transaction, Some(used)))
}
