//! Keep the newest builds of each node and results of each check: rank each table once per pass in a read turn, then delete in bounded writer turns.

use std::collections::BTreeSet;

use uuid::Uuid;

use crate::warehouse_metadata::constants::{
    RANK_PRUNED_AUDIT_RESULTS_SQL, RANK_PRUNED_FINGERPRINTS_SQL, STATE_HISTORY_PRUNE_BATCH,
    STATE_HISTORY_PRUNE_RANKED,
};
use crate::warehouse_metadata::models::StateHistoryRetention;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};
use dagnet_store::store::types::Row;

/// Remove the builds and check results past the limit that one ranking names; returns rows deleted and whether more remain. Syncs only add newer rows, which keep a ranked row past the limit. A sync that removes a node's newer rows after the ranking leaves it as one removing them just after a whole-table prune would.
pub(crate) async fn prune_state_history(
    store: &ControlStore,
    retention: StateHistoryRetention,
) -> Result<(usize, bool), ControlError> {
    let ranking: Vec<Parameter> = vec![
        Parameter::Integer(i64::from(retention.kept_versions(store))),
        Parameter::Integer(STATE_HISTORY_PRUNE_RANKED as i64),
    ];
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, fingerprints) =
        query(transaction, RANK_PRUNED_FINGERPRINTS_SQL, ranking.clone()).await?;
    let (transaction, results) = query(transaction, RANK_PRUNED_AUDIT_RESULTS_SQL, ranking).await?;
    commit(transaction).await?;
    let more = fingerprints.len() == STATE_HISTORY_PRUNE_RANKED
        || results.len() == STATE_HISTORY_PRUNE_RANKED;
    let mut deleted = 0;
    for page in event_ids(&fingerprints)?.chunks(STATE_HISTORY_PRUNE_BATCH) {
        deleted += delete_page(
            store,
            ("sqb_warehouse_fingerprints", "definition_text_hash"),
            page,
        )
        .await?;
    }
    for page in event_ids(&results)?.chunks(STATE_HISTORY_PRUNE_BATCH) {
        deleted += delete_page(store, ("sqb_warehouse_audit_results", "event_id"), page).await?;
    }
    Ok((deleted, more))
}

/// Delete one page of `table`'s ranked rows in one writer turn, returning `returned` of each; a page of builds also deletes the source texts no build or snapshot still names.
async fn delete_page(
    store: &ControlStore,
    (table, returned): (&'static str, &'static str),
    page: &[Uuid],
) -> Result<usize, ControlError> {
    let ids: Vec<Parameter> = page.iter().copied().map(Parameter::Id).collect();
    let sql: String = format!(
        "DELETE FROM {table} WHERE event_id IN ({}) RETURNING {returned}",
        Parameter::placeholders(1..=ids.len())
    );
    write(store, |transaction| async move {
        let (mut transaction, rows) = query(transaction, &sql, ids).await?;
        let texts: Vec<Parameter> = rows
            .iter()
            .filter_map(|row| row.get("definition_text_hash")?.as_str())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|hash| Parameter::Text(hash.to_owned()))
            .collect();
        if !texts.is_empty() {
            (transaction, _) = query(
                transaction,
                &format!(
                    "DELETE FROM sqb_source_texts WHERE text_hash IN ({}) \
                     AND NOT EXISTS (SELECT 1 FROM sqb_warehouse_fingerprints f WHERE f.definition_text_hash=sqb_source_texts.text_hash) \
                     AND NOT EXISTS (SELECT 1 FROM sqb_snapshot_sources s WHERE s.text_hash=sqb_source_texts.text_hash)",
                    Parameter::placeholders(1..=texts.len())
                ),
                texts,
            )
            .await?;
        }
        Ok((transaction, rows.len()))
    })
    .await
}

/// The event IDs a ranking named.
fn event_ids(rows: &[Row]) -> Result<Vec<Uuid>, ControlError> {
    let mut ids: Vec<Uuid> = Vec::with_capacity(rows.len());
    for row in rows {
        let id: &str = row["event_id"].as_str().ok_or_else(|| {
            ControlError::Invalid("a ranked state-history row has no event ID".into())
        })?;
        ids.push(id.parse().map_err(|error: uuid::Error| {
            ControlError::Invalid(format!("a ranked state-history row's event ID: {error}"))
        })?);
    }
    Ok(ids)
}
