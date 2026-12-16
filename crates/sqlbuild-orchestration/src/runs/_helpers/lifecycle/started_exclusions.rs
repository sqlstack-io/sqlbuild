//! What each group member read without waiting for when it started, from its claim rather than stored again.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::group_outcomes::models::NotWaitedFor;
use crate::runs::constants::{NODES_PER_STATEMENT, NOT_WAITED_FOR_KEY};
use crate::runs::models::RunRecord;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// Set `not_waited_for` on each claimed group member from its `run_claimed` event; one that recorded none, or that this release can't read, keeps an empty list, so it never fails the listing.
pub(crate) async fn started_exclusions(
    mut transaction: ControlTransaction,
    runs: &mut [RunRecord],
) -> Result<ControlTransaction, ControlError> {
    let members: Vec<String> = runs
        .iter()
        .filter(|run| run.parent_run_id.is_some())
        .map(|run| format!("scheduler/{}", run.run_id))
        .collect();
    let mut found: BTreeMap<Uuid, Vec<NotWaitedFor>> = BTreeMap::new();
    for chunk in members.chunks(NODES_PER_STATEMENT) {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT run_id, payload FROM recall_events WHERE event_type='run_claimed' \
                 AND producer='scheduler' AND invocation_id IN ({})",
                Parameter::placeholders(1..=chunk.len())
            ),
            chunk.iter().cloned().map(Parameter::Text).collect(),
        )
        .await?;
        for row in rows {
            let payload: serde_json::Value = match &row["payload"] {
                serde_json::Value::String(text) => {
                    serde_json::from_str(text).unwrap_or_default()
                }
                other => other.clone(),
            };
            let (Some(run_id), Ok(facts)) = (
                row["run_id"].as_str().and_then(|id| id.parse::<Uuid>().ok()),
                serde_json::from_value::<Vec<NotWaitedFor>>(payload[NOT_WAITED_FOR_KEY].clone()),
            ) else {
                continue;
            };
            found.insert(run_id, facts);
        }
    }
    for run in runs.iter_mut() {
        run.not_waited_for = found.remove(&run.run_id).unwrap_or_default();
    }
    Ok(transaction)
}
