use sqlbuild_core::execution_graph::models::Outcome;
use sqlbuild_orchestration::group_outcomes::models::UpstreamNodeOutcome;

/// A member's build over `edges`, seeded with upstream members' nodes, and the skip origin of one node.
pub(super) struct SkipOriginTestCase {
    pub(super) description: &'static str,
    pub(super) edges: Vec<(&'static str, &'static str)>,
    /// Upstream members' nodes, each failed or not run, with its root in job `nightly`.
    pub(super) seeds: Vec<(&'static str, UpstreamNodeOutcome)>,
    pub(super) selected: Vec<&'static str>,
    /// How this build's own nodes ended, recorded after seeding.
    pub(super) recorded: Vec<(&'static str, Outcome)>,
    pub(super) node: &'static str,
    pub(super) expected_root: &'static str,
    pub(super) expected_job: Option<&'static str>,
}
