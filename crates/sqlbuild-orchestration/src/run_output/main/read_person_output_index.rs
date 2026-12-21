//! How much each node of a run printed, what its nodes logged, and one node's error and warning lines; output can quote warehouse data, so it needs view.evidence.

use serde_json::json;

use crate::authorization::models::Action;
use crate::run_output::_helpers::reads::views::output_index;
use crate::run_output::models::RunOutputIndex;
use crate::run_output::types::PersonRunRead;
use dagnet_server::evidence::constants::REPEATED_READ_AUDIT;
use dagnet_server::evidence::main::sensitive_run_read::sensitive_run_read;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// `None` when the run is not in this location and target; `node` names whose marks to include; each read is audited.
pub async fn read_person_output_index(
    store: &ControlStore,
    (credentials, run, default_role): PersonRunRead<'_>,
    node: Option<&str>,
) -> Result<Option<RunOutputIndex>, ControlError> {
    let run_id = run.2;
    sensitive_run_read(
        store,
        credentials,
        (run, default_role, Action::ViewEvidence),
        ((
            "output.index",
            async move |transaction, _| output_index(transaction, (run_id, node)).await,
            |index: &RunOutputIndex| json!({"nodes": index.nodes.len(), "logs": index.logs.len(), "node": node}),
        ), Some(REPEATED_READ_AUDIT)),
    )
    .await
}
