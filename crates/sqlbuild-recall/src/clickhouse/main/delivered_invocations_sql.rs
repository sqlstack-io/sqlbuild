//! `delivered_invocations_sql`: which of some invocations a ClickHouse store holds whole: its header and a delivery row.

use crate::clickhouse::_helpers::literals::{string_literal, value_literal};
use crate::records::models::RecallValue;
use crate::schema::main::clickhouse_relation::clickhouse_relation;
use crate::schema::main::table_spec::table_spec;
use crate::schema::models::{ColumnType, DdlOptions, Table};
use crate::writer::models::DeliveryStream;

/// A store holds an invocation whole once it has the invocation's header and its invocation-stream delivery row, whatever its `flush_complete`. Every writer, a session, a live copy and the location's copy, writes the header before any delivery row; releases before this one wrote the delivery rows first, so a delivery row without a header is a copy they left unfinished. Bounding the start prunes partitions; existence is all it asks, so no `FINAL`. Column: `invocation_id`. `None` for no IDs.
#[must_use]
pub fn delivered_invocations_sql(
    invocation_ids: &[String],
    started_since: &str,
    options: &DdlOptions,
) -> Option<String> {
    if invocation_ids.is_empty() {
        return None;
    }
    let listed: String = invocation_ids
        .iter()
        .map(|id| string_literal(id))
        .collect::<Vec<String>>()
        .join(", ");
    let since: String = value_literal(
        &RecallValue::Text(started_since.to_owned()),
        ColumnType::Timestamp,
    );
    Some(format!(
        "SELECT DISTINCT invocation_id FROM {} WHERE invocation_started_at >= {since} \
         AND stream = {} AND invocation_id IN ({listed}) AND invocation_id IN \
         (SELECT invocation_id FROM {} WHERE invocation_started_at >= {since} \
         AND invocation_id IN ({listed}))",
        clickhouse_relation(table_spec(Table::Delivery).name, options),
        string_literal(DeliveryStream::Invocation.as_str()),
        clickhouse_relation(table_spec(Table::Invocations).name, options),
    ))
}
