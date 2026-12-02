//! `delivered_invocations_sql`: which of some invocations a ClickHouse store holds the invocations row of.

use crate::clickhouse::_helpers::literals::{string_literal, value_literal};
use crate::records::models::RecallValue;
use crate::schema::main::clickhouse_relation::clickhouse_relation;
use crate::schema::main::table_spec::table_spec;
use crate::schema::models::{ColumnType, DdlOptions, Table};

/// The table is ordered by start time, then ID, so bounding the start prunes partitions and granules; existence is all it asks, so no `FINAL`. Column: `invocation_id`. `None` for no IDs.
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
         AND invocation_id IN ({})",
        clickhouse_relation(table_spec(Table::Invocations).name, options),
        value_literal(
            &RecallValue::Text(started_since.to_owned()),
            ColumnType::Timestamp
        ),
        listed.join(", ")
    ))
}
