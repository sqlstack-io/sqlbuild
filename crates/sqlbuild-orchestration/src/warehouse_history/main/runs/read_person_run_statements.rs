//! A run's statement metadata needs view on every current node; the SQL text has its own read.

use std::sync::Arc;

use uuid::Uuid;

use crate::warehouse_history::_helpers::run_recall::shared_run_statements;
use crate::warehouse_history::models::RunStatementRecord;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::evidence::main::run_read::run_read;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// The person's page of statements after cursor `page.0`, at most `page.1`, shared with concurrent askers; `None` outside the scope.
pub async fn read_person_run_statements(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (run, page): ((Uuid, &str, Uuid), (i64, u32)),
    default_role: DefaultRole,
) -> Result<Option<Arc<Vec<RunStatementRecord>>>, Arc<ControlError>> {
    let Some(()) = run_read(
        store,
        credentials,
        (
            run,
            default_role,
            None::<crate::authorization::models::Action>,
        ),
        async |transaction, _| Ok((transaction, ())),
    )
    .await
    .map_err(Arc::new)?
    else {
        return Ok(None);
    };
    shared_run_statements(store, run.2, page).await.map(Some)
}
