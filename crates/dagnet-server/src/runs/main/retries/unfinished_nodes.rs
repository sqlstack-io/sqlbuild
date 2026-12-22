use crate::runs::constants::{NODE_FAILED, SKIPPED_RUN_NODE_STATUS};
use std::collections::BTreeSet;
/// The unfinished nodes that belong to this member rather than a failed upstream member.
pub fn unfinished_nodes(
    selection: &BTreeSet<String>,
    rows: &[dagnet_store::store::types::Row],
) -> BTreeSet<String> {
    let self_skipped: BTreeSet<&str> = rows
        .iter()
        .filter(|row| {
            row["status"] == SKIPPED_RUN_NODE_STATUS && row["skipped_because_of"].is_null()
        })
        .filter_map(|row| row["node_key"].as_str())
        .collect();
    rows.iter()
        .filter(|row| {
            row["status"] == NODE_FAILED
                || match row["skipped_because_of"].as_str() {
                    None => row["status"] != SKIPPED_RUN_NODE_STATUS,
                    Some(cause) => selection.contains(cause) && !self_skipped.contains(cause),
                }
        })
        .filter_map(|row| row["node_key"].as_str().map(str::to_owned))
        .collect()
}
