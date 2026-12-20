//! Decode several snapshots' immutable documents within the caller's consistent snapshot transaction.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use uuid::Uuid;

use crate::snapshots::constants::SNAPSHOTS_PER_STATEMENT;
use crate::snapshots::main::reads::decode_documents::decode_documents;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;

/// Each snapshot's documents, all kinds or only `kinds`, 100 snapshots per statement; an empty `kinds` reads none.
pub(crate) async fn read_snapshots_documents(
    mut transaction: ControlTransaction,
    snapshot_ids: &BTreeSet<Uuid>,
    kinds: Option<&[&str]>,
) -> Result<(ControlTransaction, BTreeMap<Uuid, BTreeMap<String, Value>>), ControlError> {
    if kinds.is_some_and(<[&str]>::is_empty) {
        return Ok((transaction, BTreeMap::new()));
    }
    let ids: Vec<Uuid> = snapshot_ids.iter().copied().collect();
    let mut rows: Vec<Row> = Vec::new();
    for chunk in ids.chunks(SNAPSHOTS_PER_STATEMENT) {
        let mut parameters: Vec<Parameter> = chunk.iter().copied().map(Parameter::Id).collect();
        let mut filter = String::new();
        if let Some(kinds) = kinds {
            let first = parameters.len() + 1;
            parameters.extend(kinds.iter().map(|kind| Parameter::Text((*kind).into())));
            filter = format!(
                " AND d.kind IN ({})",
                Parameter::placeholders(first..=parameters.len())
            );
        }
        let select = format!(
            "SELECT d.snapshot_id, d.kind, {} AS body FROM sqb_snapshot_documents d JOIN sqb_documents b \
             ON b.document_hash=d.document_hash WHERE d.snapshot_id IN ({}){filter}",
            transaction.hex_column("b.body"),
            Parameter::placeholders(1..=chunk.len()),
        );
        let page;
        (transaction, page) = query(transaction, &select, parameters).await?;
        rows.extend(page);
    }
    let documents = tokio::task::spawn_blocking(move || {
        let mut by_snapshot: BTreeMap<Uuid, Vec<Row>> = BTreeMap::new();
        for row in rows {
            let snapshot_id: Uuid = serde_json::from_value(row["snapshot_id"].clone())
                .map_err(|error| ControlError::Schema(format!("document snapshot: {error}")))?;
            by_snapshot.entry(snapshot_id).or_default().push(row);
        }
        by_snapshot
            .into_iter()
            .map(|(snapshot_id, rows)| Ok((snapshot_id, decode_documents(rows)?)))
            .collect::<Result<BTreeMap<_, _>, ControlError>>()
    })
    .await??;
    Ok((transaction, documents))
}
