//! Embed Recall in the control database so run facts and projections share one transaction.

use std::future::Future;
use std::pin::Pin;

use sqlbuild_recall::schema::main::control_table_statements::control_table_statements;
use sqlbuild_recall::schema::main::control_view_statements::control_view_statements;

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;

/// Recall's tables and views for PostgreSQL when `postgres`, else SQLite.
pub(crate) fn recall_schema(postgres: bool) -> Vec<String> {
    let mut statements = control_table_statements(postgres);
    statements.extend(control_view_statements(postgres));
    statements
}

/// Create each Recall view the store lacks, as this release defines it, after the migrations dropped the views they change.
pub(crate) fn recreate_recall_views(
    mut transaction: ControlTransaction,
) -> Pin<Box<dyn Future<Output = Result<ControlTransaction, ControlError>> + Send>> {
    Box::pin(async move {
        for statement in control_view_statements(transaction.is_postgres()) {
            (transaction, _) = query(transaction, &statement, vec![]).await?;
        }
        Ok(transaction)
    })
}
