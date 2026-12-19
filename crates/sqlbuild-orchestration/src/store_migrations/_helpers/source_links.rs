//! Older servers insert links per node and delete by snapshot. Refusing their inserts would strand staged bodies.

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;

/// The rules or triggers that send older servers' writes to `sqb_snapshot_sources` on to `sqb_source_links`. They are kept apart from the SQL files, which split statements at every semicolon.
pub(crate) fn legacy_write_statements(postgres: bool) -> Vec<String> {
    let statements = if postgres {
        [
            "CREATE RULE insert_source AS ON INSERT TO sqb_snapshot_sources DO INSTEAD \
             INSERT INTO sqb_source_links (snapshot_id, node_key, kind, text_hash) \
             VALUES (NEW.snapshot_id, NEW.node_key, NEW.kind, NEW.text_hash)",
            "CREATE RULE delete_source AS ON DELETE TO sqb_snapshot_sources DO INSTEAD \
             DELETE FROM sqb_source_links WHERE snapshot_id=OLD.snapshot_id \
             AND node_key=OLD.node_key AND kind=OLD.kind",
        ]
    } else {
        [
            "CREATE TRIGGER insert_source INSTEAD OF INSERT ON sqb_snapshot_sources BEGIN \
             INSERT INTO sqb_source_links (snapshot_id, node_key, kind, text_hash) \
             VALUES (NEW.snapshot_id, NEW.node_key, NEW.kind, NEW.text_hash); END",
            "CREATE TRIGGER delete_source INSTEAD OF DELETE ON sqb_snapshot_sources BEGIN \
             DELETE FROM sqb_source_links WHERE snapshot_id=OLD.snapshot_id \
             AND node_key=OLD.node_key AND kind=OLD.kind; END",
        ]
    };
    statements.map(str::to_owned).into()
}

/// Migration 0032's data step: accept older servers' writes, and carry the renamed table's grants over to the view on PostgreSQL.
pub(crate) async fn allow_legacy_writes(
    mut transaction: ControlTransaction,
) -> Result<ControlTransaction, ControlError> {
    for statement in legacy_write_statements(transaction.is_postgres()) {
        (transaction, _) = query(transaction, &statement, vec![]).await?;
    }
    if transaction.is_postgres() {
        (transaction, _) = query(transaction, include_str!("source_grants.sql"), vec![]).await?;
    }
    Ok(transaction)
}

/// Core migration 0036's data step: SQLite rebuilds `sqb_source_links` and recreates the view, which drops the view's triggers, so this adds them back. PostgreSQL keeps its rules.
pub(crate) async fn restore_legacy_writes(
    mut transaction: ControlTransaction,
) -> Result<ControlTransaction, ControlError> {
    if !transaction.is_postgres() {
        for statement in legacy_write_statements(false) {
            (transaction, _) = query(transaction, &statement, vec![]).await?;
        }
    }
    Ok(transaction)
}
