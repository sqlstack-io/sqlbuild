//! Statement SQL needs view.sql on every node the run selected, and each read is audited like node SQL.

use serde_json::json;
use uuid::Uuid;

use crate::authorization::models::Action;
use crate::warehouse_history::_helpers::run_recall::statement_sql_in;
use crate::warehouse_history::models::RunStatementSql;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::evidence::main::sensitive_run_read::sensitive_run_read;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// `None` when the run is not here or the statement is not one of its own.
pub async fn read_person_run_statement_sql(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (run, statement_id): ((Uuid, &str, Uuid), &str),
    default_role: DefaultRole,
) -> Result<Option<RunStatementSql>, ControlError> {
    Ok(sensitive_run_read(
        store,
        credentials,
        (run, default_role, Action::ViewSql),
        ((
            "sql.read",
            async |transaction, scope| statement_sql_in(transaction, scope, statement_id).await,
            |sql: &Option<RunStatementSql>| json!({"statement_id": statement_id, "found": sql.is_some()}),
        ), None),
    )
    .await?
    .flatten())
}
