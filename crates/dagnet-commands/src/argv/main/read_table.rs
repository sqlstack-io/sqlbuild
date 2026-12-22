use crate::argv::_helpers::table::TableReader;
use crate::argv::models::ParserSpec;

/// Resolve the host's actions and shared actions in declaration order.
pub fn read_table(table: &serde_json::Value) -> ParserSpec {
    TableReader { next_id: 0 }.parser(table)
}
