use crate::declarations::constants::SEED_KEY_PREFIX;
use dagnet_server::groups::models::JobGroupWaits;
use std::collections::{BTreeMap, BTreeSet};
/// Each member waits for every other member that builds a node its nodes read, unless it builds that node too.
pub fn group_wait_graph(
    selections: &BTreeMap<String, BTreeSet<String>>,
    deps: &BTreeMap<String, BTreeSet<String>>,
) -> JobGroupWaits {
    dagnet_server::groups::main::group_wait_graph::group_wait_graph(selections, deps, |key| {
        key.starts_with(SEED_KEY_PREFIX)
    })
}
