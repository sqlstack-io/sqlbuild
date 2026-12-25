//! `delivered_invocations`: which of some invocations a store holds a delivery row of, the rows a session writes at close and a copy writes last.

use std::collections::BTreeSet;

use crate::schema::main::table_spec::table_spec;
use crate::schema::models::Table;
use crate::store::constants::DELIVERED_IDS_PER_STATEMENT;
use crate::store::errors::{StoreError, StoreErrorKind};
use crate::store::models::SqliteStore;
use crate::writer::models::DeliveryStream;

/// Each ID is one probe of the table's unique key, at the invocation stream's row, which every session and copy writes with the other streams'. A header, heartbeats or events alone never count as delivered: a live writer records the header first.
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
                "SELECT invocation_id FROM {} WHERE stream = '{}' AND invocation_id IN ({})",
                table_spec(Table::Delivery).name,
                DeliveryStream::Invocation.as_str(),
                placeholders.join(", ")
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
