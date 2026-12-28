//! The distinct warehouse destinations in a published generation.
use crate::snapshots::models::SnapshotNode;
use crate::warehouse_metadata::models::WarehouseStateLocation;
use std::collections::{BTreeMap, BTreeSet};
pub fn state_destinations(
    nodes: &BTreeMap<String, SnapshotNode>,
) -> BTreeSet<WarehouseStateLocation> {
    nodes
        .values()
        .filter_map(|node| {
            let destination = &node.definition["destination"];
            Some(WarehouseStateLocation {
                database: destination["database"].as_str().map(str::to_owned),
                schema: destination["schema"].as_str()?.to_owned(),
            })
        })
        .collect()
}
