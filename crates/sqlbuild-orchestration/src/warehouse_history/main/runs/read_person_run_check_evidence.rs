//! A check result's kept rows in a run need view.evidence on every node the run selected, and each read is audited like a check's evidence.

use serde_json::json;
use uuid::Uuid;

use crate::authorization::models::Action;
use crate::warehouse_history::_helpers::run_recall::check_evidence_in;
use crate::warehouse_history::models::CheckEvidence;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::evidence::main::sensitive_run_read::sensitive_run_read;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// `None` when the run is not here or the result is not one of its own.
pub async fn read_person_run_check_evidence(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (run, result_id): ((Uuid, &str, Uuid), &str),
    default_role: DefaultRole,
) -> Result<Option<CheckEvidence>, ControlError> {
    Ok(sensitive_run_read(
        store,
        credentials,
        (run, default_role, Action::ViewEvidence),
        ((
            "evidence.read",
            async |transaction, scope| check_evidence_in(transaction, scope, result_id).await,
            |evidence: &Option<CheckEvidence>| json!({"result_id": result_id, "rows": evidence.as_ref().map(|e| e.rows.len())}),
        ), None),
    )
    .await?
    .flatten())
}
