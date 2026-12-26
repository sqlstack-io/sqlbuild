//! `delivered_invocations`: which of some invocations a store holds whole: its header and a delivery row.

use std::collections::BTreeSet;

use crate::schema::main::table_spec::table_spec;
use crate::schema::models::Table;
use crate::store::constants::DELIVERED_IDS_PER_STATEMENT;
use crate::store::errors::{StoreError, StoreErrorKind};
use crate::store::models::SqliteStore;
use crate::writer::models::DeliveryStream;

/// A store holds an invocation whole once it has the invocation's header and its invocation-stream delivery row, whatever its `flush_complete`. Every writer, a session, a live copy and the location's copy, writes the header before any delivery row; releases before this one wrote the delivery rows first, so a delivery row without a header is a copy they left unfinished. Each ID is one probe of each table's unique key.
pub fn delivered_invocations(
    store: &SqliteStore,
    invocation_ids: &[String],
) -> Result<BTreeSet<String>, StoreError> {
    let mut delivered: BTreeSet<String> = BTreeSet::new();
    for chunk in invocation_ids.chunks(DELIVERED_IDS_PER_STATEMENT) {
        let placeholders: Vec<String> =
            (1..=chunk.len()).map(|index| format!("?{index}")).collect();
        let found: rusqlite::Result<Vec<String>> = store
            .connection
            .prepare(&format!(
                "SELECT delivery.invocation_id FROM {} AS delivery WHERE delivery.stream = '{}' \
                 AND delivery.invocation_id IN ({}) AND EXISTS (SELECT 1 FROM {} AS header \
                 WHERE header.invocation_id = delivery.invocation_id)",
                table_spec(Table::Delivery).name,
                DeliveryStream::Invocation.as_str(),
                placeholders.join(", "),
                table_spec(Table::Invocations).name
            ))
            .and_then(|mut statement| {
                statement
                    .query_map(rusqlite::params_from_iter(chunk), |row| row.get(0))
                    .and_then(Iterator::collect)
            });
        let found: Vec<String> = found.map_err(|error| {
            StoreError::new(
                StoreErrorKind::Other,
                format!("could not find delivered invocations: {error}"),
            )
        })?;
        delivered.extend(found);
    }
    Ok(delivered)
}
