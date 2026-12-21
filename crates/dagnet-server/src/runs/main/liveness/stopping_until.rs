use crate::runs::main::liveness::stopping_steps::stopping_steps;
use crate::runs::types::StopEvent;
use chrono::{DateTime, Utc};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
use std::collections::BTreeMap;
use uuid::Uuid;
/// When the last Python step each of `run_ids` reported stopping reaches the end of its cancel grace, by run.
pub async fn stopping_until<E: StopEvent>(
    transaction: ControlTransaction,
    run_ids: &[Uuid],
) -> Result<(ControlTransaction, BTreeMap<Uuid, DateTime<Utc>>), ControlError> {
    let (transaction, steps) = stopping_steps::<E>(transaction, run_ids).await?;
    let until: BTreeMap<Uuid, DateTime<Utc>> = steps
        .into_iter()
        .filter_map(|(run_id, steps)| Some((run_id, steps.into_values().max()?)))
        .collect();
    Ok((transaction, until))
}
