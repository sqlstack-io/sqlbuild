//! A discovered set as a discover function returns it and as the snapshot keeps it.

use std::collections::BTreeSet;

use dagnet_server::discovered_sets::types::DiscoveredSets;

use dagnet_server::discovered_sets::models::DiscoveredSet;
use serde::{Deserialize, Serialize};

/// What a location asks its runtime interpreter to publish, and which sets to discover again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryPublishRequest {
    pub generation: i64,
    /// The discover functions to call again; `None` calls every one.
    pub rediscover: Option<BTreeSet<String>>,
    /// The sets of the last publication, reused for every function not called again.
    pub previous: DiscoveredSets,
    /// Whether a set that fails with no result of its own reads its last good one from the server.
    pub seed: bool,
}

/// A location's `check_every` request: call one discover function again without publishing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiscoveredSetCheck {
    pub check_discovered: String,
    pub previous: Option<DiscoveredSet>,
}

/// The runtime's reply to a check: the set after the call, and whether its result changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiscoveredSetChecked {
    /// `None` when the runtime holds no compiled project, or the function no longer exists.
    pub set: Option<DiscoveredSet>,
    pub changed: bool,
}
