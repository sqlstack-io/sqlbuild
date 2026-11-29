//! Worker reports and automatic-retry reads through the public run lifecycle.

use uuid::Uuid;

use crate::credentials::models::{AuditContext, DefaultRole};
use crate::runs::main::execution::change_run::change_run;
use crate::runs::models::{NodeOutcome, RunAuthority, RunChange, RunChangeRequest, RunClaim};
use crate::runs::tests::helpers::{json_column, rows};
use crate::store::models::{ControlStore, Parameter};
use crate::warehouse_history::main::runs::read_person_run_events::read_person_run_events;

/// The worker of `claim` reports `change`.
pub(crate) async fn report(store: &ControlStore, claim: &RunClaim, change: RunChange) {
    change_run(
        store,
        RunAuthority::Worker {
            run_id: claim.request.run_id,
            claim_id: claim.claim_id,
        },
        &RunChangeRequest {
            event_id: Uuid::now_v7(),
            run_id: claim.request.run_id,
            claim_id: Some(claim.claim_id),
            change,
        },
    )
    .await
    .expect("worker fact");
}

pub(crate) fn node_finished(node_key: &str, outcome: NodeOutcome) -> RunChange {
    RunChange::NodeFinished {
        node_key: node_key.into(),
        outcome,
        rows_affected: Some(1),
        table_rows: None,
        no_change_reason: None,
        error_code: None,
        skipped_because_of: None,
        error_message: None,
        phase: None,
    }
}

/// The automatic retries of `source_run_id`: their status and selection, oldest first.
pub(crate) async fn retries_of(
    store: &ControlStore,
    source_run_id: Uuid,
) -> Vec<(String, Vec<String>)> {
    rows(
        store,
        "SELECT status, selection_json FROM sqb_runs WHERE rerun_of_run_id=$1 AND requested_by='system:retry' ORDER BY queued_at, run_id",
        vec![Parameter::Id(source_run_id)],
    )
    .await
    .iter()
    .map(|row| {
        let selection = json_column(&row["selection_json"]);
        (
            row["status"].as_str().unwrap_or_default().to_owned(),
            serde_json::from_value(selection).expect("selection"),
        )
    })
    .collect()
}

/// The messages of the events recorded on `run_id`, oldest first, as a person reads them.
pub(crate) async fn messages_of(
    store: &ControlStore,
    (context, admin): (&AuditContext, Uuid),
    (location, run_id): (Uuid, Uuid),
) -> Vec<String> {
    read_person_run_events(
        store,
        (context, admin),
        ((location, "development", run_id), (0, 1000, &[])),
        DefaultRole::None,
    )
    .await
    .expect("events")
    .expect("run")
    .into_iter()
    .filter_map(|event| event.message)
    .collect()
}
