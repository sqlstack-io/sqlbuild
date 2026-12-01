//! Failed runs' Recall facts for their `run_failed` events: audit failures, the failing invocation's error and the phases it reported.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::runs::constants::SUPERSEDED_CHILD;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};
use crate::warehouse_history::_helpers::run_failures::read_members_failure_recall;
use crate::warehouse_history::models::RunFailureRecall;

/// Runs whose group members are read per statement: a full page of runs, well inside every store's bound-parameter limit.
const RUNS_PER_STATEMENT: usize = 1_000;

/// Each run's audit failures (the first `limit` by name), failing invocation and reported phases, over the run and its current group members.
pub(crate) async fn read_run_failure_recalls(
    mut transaction: ControlTransaction,
    (run_ids, limit): (&[Uuid], usize),
) -> Result<(ControlTransaction, BTreeMap<Uuid, RunFailureRecall>), ControlError> {
    let parse = |value: &serde_json::Value| {
        Uuid::parse_str(value.as_str().unwrap_or_default())
            .map_err(|error| ControlError::Schema(format!("stored run ID: {error}")))
    };
    // Ordered by run ID, so the first member with an error names the run's, as one run read alone would.
    let mut members: BTreeMap<Uuid, BTreeSet<Uuid>> = run_ids
        .iter()
        .map(|run_id| (*run_id, BTreeSet::from([*run_id])))
        .collect();
    for chunk in run_ids.chunks(RUNS_PER_STATEMENT) {
        let placeholders: Vec<String> =
            (1..=chunk.len()).map(|index| format!("${index}")).collect();
        let children;
        (transaction, children) = query(
            transaction,
            &format!(
                "SELECT r.run_id, r.parent_run_id FROM sqb_runs r \
                 WHERE r.parent_run_id IN ({}) AND NOT {SUPERSEDED_CHILD}",
                placeholders.join(", ")
            ),
            chunk.iter().copied().map(Parameter::Id).collect(),
        )
        .await?;
        for child in children {
            members
                .entry(parse(&child["parent_run_id"])?)
                .or_default()
                .insert(parse(&child["run_id"])?);
        }
    }
    let every: Vec<Uuid> = members
        .values()
        .flatten()
        .copied()
        .collect::<BTreeSet<Uuid>>()
        .into_iter()
        .collect();
    let (transaction, found) = read_members_failure_recall(transaction, &every).await?;
    let mut recalls = BTreeMap::new();
    for (run_id, group) in members {
        let mut recall = RunFailureRecall::default();
        for member in group {
            let Some(facts) = found.get(&member) else {
                continue;
            };
            recall.audit_count += facts.audit_count;
            recall.audits.extend(facts.audits.iter().cloned());
            recall.phases.extend(facts.phases.iter().cloned());
            recall.invocation_error = recall
                .invocation_error
                .or_else(|| facts.invocation_error.clone());
        }
        recall
            .audits
            .sort_by(|left, right| left.name.cmp(&right.name));
        recall.audits.truncate(limit);
        recalls.insert(run_id, recall);
    }
    Ok((transaction, recalls))
}
