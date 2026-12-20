//! Older servers insert links per node and delete by snapshot. Refusing their inserts would strand staged bodies.

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;

/// Submit triggers intact: the SQL migration files split statements at every semicolon.
pub(crate) async fn allow_legacy_writes(
    mut transaction: ControlTransaction,
) -> Result<ControlTransaction, ControlError> {
    let statements = if transaction.is_postgres() {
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
    for statement in statements {
        (transaction, _) = query(transaction, statement, vec![]).await?;
    }
    if transaction.is_postgres() {
        (transaction, _) = query(transaction, include_str!("source_grants.sql"), vec![]).await?;
    }
    Ok(transaction)
}
