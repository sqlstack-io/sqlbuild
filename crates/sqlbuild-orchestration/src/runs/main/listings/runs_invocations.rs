//! Many runs' Recall invocations in one statement per chunk: each scheduler's and, once claimed, its worker's.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::runs::constants::RUNS_PER_STATEMENT;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Each run's `scheduler/<run>`, then `worker/<claim>` when its scheduler's latest claim names one.
pub(crate) async fn runs_invocations(
    mut transaction: ControlTransaction,
    run_ids: &[Uuid],
) -> Result<(ControlTransaction, BTreeMap<Uuid, Vec<String>>), ControlError> {
    let mut namespaces: BTreeMap<Uuid, Vec<String>> = run_ids
        .iter()
        .map(|run_id| (*run_id, vec![format!("scheduler/{run_id}")]))
        .collect();
    let mut latest: BTreeSet<Uuid> = BTreeSet::new();
    for chunk in run_ids.chunks(RUNS_PER_STATEMENT) {
        let placeholders: Vec<String> =
            (1..=chunk.len()).map(|index| format!("${index}")).collect();
        let claims;
        (transaction, claims) = query(
            transaction,
            &format!(
                "SELECT invocation_id, payload FROM recall_events WHERE invocation_id IN ({}) \
                 AND event_type='run_claimed' ORDER BY invocation_sequence DESC",
                placeholders.join(", ")
            ),
            chunk
                .iter()
                .map(|run_id| Parameter::Text(format!("scheduler/{run_id}")))
                .collect(),
        )
        .await?;
        for claim in claims {
            let invocation = claim["invocation_id"].as_str().unwrap_or_default();
            let run_id =
                Uuid::parse_str(invocation.trim_start_matches("scheduler/")).map_err(|error| {
                    ControlError::Schema(format!("stored scheduler invocation: {error}"))
                })?;
            if !latest.insert(run_id) {
                continue;
            }
            if let Some(claim_id) = claim["payload"]["claim"]["claim_id"].as_str() {
                namespaces
                    .entry(run_id)
                    .or_default()
                    .push(format!("worker/{claim_id}"));
            }
        }
    }
    Ok((transaction, namespaces))
}
