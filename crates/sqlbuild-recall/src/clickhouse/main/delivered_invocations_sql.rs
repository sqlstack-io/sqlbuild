//! `delivered_invocations_sql`: which of some invocations a ClickHouse store holds a delivery row of.

use crate::clickhouse::_helpers::literals::{string_literal, value_literal};
use crate::records::models::RecallValue;
use crate::schema::main::clickhouse_relation::clickhouse_relation;
use crate::schema::main::table_spec::table_spec;
use crate::schema::models::{ColumnType, DdlOptions, Table};
use crate::writer::models::DeliveryStream;

/// The invocation stream's delivery row counts, whatever its `flush_complete`; every session and copy writes it with the other streams'. A live writer records the header first, so the header no longer means the copy is whole. Bounding the start prunes partitions; existence is all it asks, so no `FINAL`. Column: `invocation_id`. `None` for no IDs.
#[must_use]
pub fn delivered_invocations_sql(
    invocation_ids: &[String],
    started_since: &str,
    options: &DdlOptions,
) -> Option<String> {
    if invocation_ids.is_empty() {
        return None;
    }
    let listed: Vec<String> = invocation_ids.iter().map(|id| string_literal(id)).collect();
    Some(format!(
        "SELECT DISTINCT invocation_id FROM {} WHERE invocation_started_at >= {} \
         AND stream = {} AND invocation_id IN ({})",
        clickhouse_relation(table_spec(Table::Delivery).name, options),
        value_literal(
            &RecallValue::Text(started_since.to_owned()),
            ColumnType::Timestamp
        ),
        string_literal(DeliveryStream::Invocation.as_str()),
        listed.join(", ")
    ))
}
