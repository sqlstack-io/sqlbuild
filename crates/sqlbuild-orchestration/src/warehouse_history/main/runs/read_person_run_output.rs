//! Run output and error text can quote warehouse data, so they need view.evidence on every node the run selected.

use serde_json::json;
use uuid::Uuid;

use crate::authorization::models::Action;
use crate::warehouse_history::_helpers::run_recall::run_output_in;
use crate::warehouse_history::models::RunOutput;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::evidence::constants::REPEATED_READ_AUDIT;
use dagnet_server::evidence::main::sensitive_run_read::sensitive_run_read;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// `None` when the run is not in this location and target; each read is audited like check evidence.
pub async fn read_person_run_output(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    run: (Uuid, &str, Uuid),
    default_role: DefaultRole,
) -> Result<Option<RunOutput>, ControlError> {
    sensitive_run_read(
        store,
        credentials,
        (run, default_role, Action::ViewEvidence),
        ((
            "output.read",
            run_output_in,
            |output: &RunOutput| json!({"lines": output.lines.len(), "errors": output.errors.len()}),
        ), Some(REPEATED_READ_AUDIT)),
    )
    .await
}
