use crate::execution_graph::models::{Outcome, SkipCause, Verdict};
use crate::execution_graph::types::Seed;

pub(super) struct VerdictTestCase {
    pub(super) description: &'static str,
    pub(super) edges: Vec<(&'static str, &'static str)>,
    pub(super) checks: Vec<(&'static str, &'static str)>,
    pub(super) gates: Vec<(&'static str, &'static str, bool)>,
    pub(super) recorded: Vec<(&'static str, Outcome)>,
    pub(super) node: &'static str,
    pub(super) expected_verdict: Verdict,
    pub(super) expected_held: Vec<&'static str>,
}

pub(super) struct JoinTestCase {
    pub(super) description: &'static str,
    pub(super) recorded: Vec<(&'static str, Outcome)>,
    pub(super) expected_verdict: Verdict,
}

pub(super) struct UnendedTestCase {
    pub(super) description: &'static str,
    pub(super) recorded: Vec<(&'static str, Outcome)>,
    pub(super) expected_upstream: Option<&'static str>,
}

pub(super) struct EdgeCountTestCase {
    pub(super) description: &'static str,
    pub(super) nodes: Vec<&'static str>,
    pub(super) edges: Vec<(&'static str, &'static str)>,
    pub(super) expected_edge_count: usize,
}

pub(super) struct WordingTestCase {
    pub(super) description: &'static str,
    pub(super) root: &'static str,
    pub(super) cause: SkipCause,
    pub(super) expected_reason: &'static str,
}

pub(super) struct WorkTestCase {
    pub(super) description: &'static str,
    pub(super) width: usize,
    pub(super) layers: usize,
    pub(super) expected_held: usize,
}

pub(super) struct SeedTestCase {
    pub(super) description: &'static str,
    /// Nodes another build ended, each with how and what held it back there.
    pub(super) seeded: Vec<Seed<'static>>,
    pub(super) node: &'static str,
    pub(super) expected_verdict: Verdict,
    pub(super) expected_chain: Vec<&'static str>,
}

pub(super) struct BecauseOfTestCase {
    pub(super) description: &'static str,
    pub(super) edges: Vec<(&'static str, &'static str)>,
    pub(super) gates: Vec<(&'static str, &'static str, bool)>,
    pub(super) recorded: Vec<(&'static str, Outcome)>,
    pub(super) node: &'static str,
    pub(super) expected_because_of: Option<&'static str>,
}
