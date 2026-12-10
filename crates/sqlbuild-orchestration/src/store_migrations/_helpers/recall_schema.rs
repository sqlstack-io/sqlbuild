//! Embed Recall in the control database so run facts and projections share one transaction.

use std::future::Future;
use std::pin::Pin;

use sqlbuild_recall::schema::main::control_table_statements::control_table_statements;
use sqlbuild_recall::schema::main::control_view_statements::control_view_statements;

use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlStore, ControlTransaction};

pub(crate) fn recall_schema(store: &ControlStore) -> Vec<String> {
    let postgres = matches!(store, ControlStore::Postgres(_));
    let mut statements = control_table_statements(postgres);
    statements.extend(control_view_statements(postgres));
    statements
}

/// Create each Recall view the store lacks, as this release defines it, after a migration dropped the views it changes.
pub(crate) fn recreate_recall_views(
    transaction: ControlTransaction,
) -> Pin<Box<dyn Future<Output = Result<ControlTransaction, ControlError>> + Send>> {
    Box::pin(async move {
        let mut transaction = transaction;
        for statement in control_view_statements(transaction.is_postgres()) {
            (transaction, _) = query(transaction, &statement, vec![]).await?;
        }
        Ok(transaction)
    })
}
