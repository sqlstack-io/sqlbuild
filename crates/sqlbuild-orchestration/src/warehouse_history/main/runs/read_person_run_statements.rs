//! A run's statement metadata needs view on every current node; the SQL text has its own read.

use std::sync::Arc;

use uuid::Uuid;

use crate::credentials::models::{AuditContext, DefaultRole};
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;
use crate::warehouse_history::_helpers::run_recall::run_read;
use crate::warehouse_history::_helpers::run_recall::shared_run_statements;
use crate::warehouse_history::models::RunStatementRecord;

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
        (run, default_role, None),
        async |transaction, _| Ok((transaction, ())),
    )
    .await
    .map_err(Arc::new)?
    else {
        return Ok(None);
    };
    shared_run_statements(store, run.2, page).await.map(Some)
}
