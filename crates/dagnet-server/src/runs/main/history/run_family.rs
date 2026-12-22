use crate::groups::models::RunStatus;
use crate::runs::_helpers::history::runs_where;
use crate::runs::models::FamilyPage;
use crate::runs::types::FamilyMember;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use serde_json::Value;
use std::collections::BTreeSet;
use uuid::Uuid;
/// A run and the runs its page shows beside it, changed since `since`; `None` when the run is not in this location and target. The family is read whole, a few rows, and only the runs the answer brings are described: each run whose version moved past `since`, and each group run or claimed run not ended. Those change while under way without an event that moves their version (heartbeats, waits another run clears, what members tell their group); a run still waiting in the queue, or ended, changes only by its own events. A `since` newer than the family's version gets every run, marked full.
pub async fn run_family<R: FamilyMember>(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    (run_id, since): (Uuid, Option<i64>),
    fields: &'static str,
) -> Result<(ControlTransaction, Option<FamilyPage<R>>), ControlError> {
    let parameters = vec![
        Parameter::Id(location_id),
        Parameter::Text(target.into()),
        Parameter::Integer(1000),
        Parameter::Id(run_id),
    ];
    let filter = "AND r.run_id IN (SELECT run_id FROM {prefix}runs WHERE run_id=$4 \
         UNION SELECT run_id FROM {prefix}runs WHERE parent_run_id=$4 \
         UNION SELECT run_id FROM {prefix}runs WHERE rerun_of_run_id=$4 \
         UNION SELECT parent_run_id FROM {prefix}runs WHERE run_id=$4 \
         UNION SELECT rerun_of_run_id FROM {prefix}runs WHERE run_id=$4) \
         ORDER BY r.queued_at DESC, r.run_id DESC";
    let (mut transaction, (mut runs, unreadable)) =
        runs_where::<R>(fields, transaction, filter, parameters).await?;
    if let Some(run) = unreadable.into_iter().next() {
        return Err(ControlError::Invalid(run.error));
    }
    if !runs.iter().any(|run| run.run_id() == run_id) {
        return Ok((transaction, None));
    }
    let version = runs.iter().map(|run| run.version()).max().unwrap_or(0);
    let since = since.filter(|since| *since <= version);
    let run_ids: Vec<Uuid> = runs.iter().map(|run| run.run_id()).collect();
    if let Some(since) = since {
        let unmoved: Vec<Uuid> = runs
            .iter()
            .filter(|run| run.version() <= since && !run.status().is_terminal())
            .map(|run| run.run_id())
            .collect();
        let claimed: BTreeSet<Uuid>;
        (transaction, claimed) = claimed_runs(transaction, &unmoved).await?;
        runs.retain(|run| {
            run.version() > since
                || (!run.status().is_terminal()
                    && (run.is_group()
                        || run.status() != RunStatus::Queued
                        || claimed.contains(&run.run_id())))
        });
    }
    Ok((
        transaction,
        Some(FamilyPage {
            version,
            full: since.is_none(),
            run_ids,
            runs,
        }),
    ))
}

/// Which of `run_ids` a worker has claimed.
async fn claimed_runs(
    transaction: ControlTransaction,
    run_ids: &[Uuid],
) -> Result<(ControlTransaction, BTreeSet<Uuid>), ControlError> {
    if run_ids.is_empty() {
        return Ok((transaction, BTreeSet::new()));
    }
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT run_id FROM {{prefix}}runs WHERE worker_instance IS NOT NULL AND run_id IN ({})",
            Parameter::placeholders(1..=run_ids.len())
        ),
        run_ids.iter().copied().map(Parameter::Id).collect(),
    )
    .await?;
    let claimed: Result<BTreeSet<Uuid>, ControlError> = rows
        .iter()
        .filter_map(|row| row.get("run_id").and_then(Value::as_str))
        .map(|id| Uuid::parse_str(id).map_err(|error| ControlError::Invalid(error.to_string())))
        .collect();
    Ok((transaction, claimed?))
}
