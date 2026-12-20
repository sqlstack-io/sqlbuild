//! Failed runs' Recall facts for their `run_failed` events: audit failures, the failing invocation's error and the phases it reported.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::warehouse_history::_helpers::run_failures::{
    read_group_members, read_members_failure_recall,
};
use crate::warehouse_history::models::RunFailureRecall;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Each run's first `limit` audit failures by name, reported phases and failing invocation (its first member's by run ID), over the run and its current group members.
pub(crate) async fn read_run_failure_recalls(
    transaction: ControlTransaction,
    (run_ids, limit): (&[Uuid], usize),
) -> Result<(ControlTransaction, BTreeMap<Uuid, RunFailureRecall>), ControlError> {
    let (transaction, groups) = read_group_members(transaction, run_ids).await?;
    let every: Vec<Uuid> = groups
        .values()
        .flatten()
        .copied()
        .collect::<BTreeSet<Uuid>>()
        .into_iter()
        .collect();
    let (transaction, found) = read_members_failure_recall(transaction, &every).await?;
    let mut recalls: BTreeMap<Uuid, RunFailureRecall> = BTreeMap::new();
    for (run_id, members) in groups {
        let recall = recalls.entry(run_id).or_default();
        for facts in members.iter().filter_map(|member| found.get(member)) {
            recall.audit_count += facts.audit_count;
            recall.audits.extend(facts.audits.iter().cloned());
            recall.phases.extend(facts.phases.iter().cloned());
            if recall.invocation_error.is_none() {
                recall.invocation_error.clone_from(&facts.invocation_error);
            }
        }
        recall
            .audits
            .sort_by(|left, right| left.name.cmp(&right.name));
        recall.audits.truncate(limit);
    }
    Ok((transaction, recalls))
}
