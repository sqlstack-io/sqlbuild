//! `group_skipped_versions`: the skipped versions of each of the group runs `groups`, by generation, each distinct skip once; a run whose members skipped none is absent.

use crate::run_core::runs::main::groups::recorded_skip::recorded_skip;
use crate::run_core::runs::models::SkippedVersion;
use crate::run_core::runs::types::RunHost;
use dagnet_server::runs::constants::NODES_PER_STATEMENT;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

/// The skipped versions of each of the group runs `groups`, by generation, each distinct skip once; a run whose members skipped none is absent.
pub(crate) async fn group_skipped_versions<H: RunHost>(
    mut transaction: ControlTransaction,
    groups: &[Uuid],
) -> Result<(ControlTransaction, BTreeMap<Uuid, Vec<SkippedVersion>>), ControlError> {
    let invocations: Vec<String> = groups
        .iter()
        .map(|run_id| format!("scheduler/{run_id}"))
        .collect();
    let mut skipped: BTreeMap<String, BTreeSet<SkippedVersion>> = BTreeMap::new();
    for chunk in invocations.chunks(NODES_PER_STATEMENT) {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT invocation_id, payload FROM recall_events WHERE event_type=$1 AND invocation_id IN ({})",
                Parameter::placeholders(2..=chunk.len() + 1)
            ),
            std::iter::once(Parameter::Text(H::VERSION_SKIPPED_EVENT.into()))
                .chain(chunk.iter().cloned().map(Parameter::Text))
                .collect(),
        )
        .await?;
        for row in rows {
            let payload: serde_json::Value = match &row["payload"] {
                serde_json::Value::String(text) => serde_json::from_str(text)
                    .map_err(|error| ControlError::Invalid(error.to_string()))?,
                other => other.clone(),
            };
            let invocation: String = row["invocation_id"].as_str().unwrap_or_default().to_owned();
            skipped
                .entry(invocation)
                .or_default()
                .insert(recorded_skip(&payload)?);
        }
    }
    let mut by_run: BTreeMap<Uuid, Vec<SkippedVersion>> = BTreeMap::new();
    for run_id in groups {
        if let Some(skips) = skipped.remove(&format!("scheduler/{run_id}")) {
            by_run.insert(*run_id, skips.into_iter().collect());
        }
    }
    Ok((transaction, by_run))
}
