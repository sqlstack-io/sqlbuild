//! The resources and jobs a published snapshot is planned over; the server and the CLI index the same inputs.

use std::collections::BTreeMap;

use crate::declarations::models::Definitions;
use crate::runs::_helpers::lifecycle::planner_inputs::{planner_resources, published_jobs};
use crate::runs::models::{PlannerResource, PublishedJobs};
use crate::snapshots::models::SnapshotNode;

/// The selector resources of `nodes` and the jobs and groups `definitions` declare, as planning reads them.
#[must_use]
pub fn published_planner_inputs(
    nodes: &BTreeMap<String, SnapshotNode>,
    definitions: Definitions,
) -> (Vec<PlannerResource>, PublishedJobs) {
    (planner_resources(nodes), published_jobs(definitions))
}
