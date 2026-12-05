//! The execution graph, how a node ended, and what that decides for the nodes downstream of it.

use std::collections::HashMap;

/// Why a node does not run: an upstream failed, or an upstream was not run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipCause {
    Failed,
    NotRun,
}

/// How a node ended, as far as the nodes downstream of it are concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Downstream nodes may run.
    Succeeded,
    /// Downstream nodes do not run, and this node is their root.
    Failed,
    /// This node did not run, and downstream nodes do not run either; a node held back keeps its root.
    NotRun,
    /// This node did not run, but what it last produced stands, so downstream nodes may run.
    Kept,
}

/// Whether a node runs, given what its upstream nodes did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Run,
    /// The node does not run, and neither does anything downstream of it.
    Skip {
        root: String,
        cause: SkipCause,
    },
    /// The node does not run because `root` did not succeed, but what it last produced stands.
    Keep {
        root: String,
    },
}

/// How a node joins its upstreams' outcomes once none holds it back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Join {
    /// It runs on what its upstreams left, kept output included.
    AllOf,
    /// It runs once one upstream succeeded, and keeps its output when every upstream only kept theirs.
    AnyOf,
}

/// Every node a build can run, SQL and Python alike, and every edge between them, `depends_on` included.
#[derive(Debug, Default)]
pub struct ExecutionGraph {
    pub(crate) names: Vec<String>,
    pub(crate) index: HashMap<String, usize>,
    pub(crate) downstream: Vec<Vec<usize>>,
    /// The nodes a test checks, which its failure also holds back.
    pub(crate) checks: HashMap<usize, Vec<usize>>,
    /// A node's gating upstreams; one succeeded frontier gate runs it, else any unsucceeded gate keeps it.
    pub(crate) gates: HashMap<usize, Vec<(usize, bool)>>,
    /// The upstreams of each node that joins any of them.
    pub(crate) any_of: HashMap<usize, Vec<usize>>,
    pub(crate) edges: usize,
}

impl ExecutionGraph {
    /// How many distinct edges the graph holds.
    #[must_use]
    pub fn edge_count(&self) -> usize {
        self.edges
    }

    /// The index of the node `id`, if the graph holds it.
    #[must_use]
    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.index.get(id).copied()
    }
}

/// What a build's completed nodes decided so far: for each node held back, its root and why.
#[derive(Debug, Default)]
pub struct Outcomes {
    pub(crate) held: Vec<Option<(usize, SkipCause)>>,
    pub(crate) ended: Vec<Option<Outcome>>,
    /// Nodes visited while holding nodes back, for the guard that bounds the work per completion.
    pub visits: u64,
}

impl Outcomes {
    /// Nothing decided yet, for every node of `graph`.
    #[must_use]
    pub fn for_graph(graph: &ExecutionGraph) -> Self {
        let count: usize = graph.names.len();
        Self {
            held: vec![None; count],
            ended: vec![None; count],
            visits: 0,
        }
    }

    /// The root and cause holding back the node at `index`, if one does.
    #[must_use]
    pub fn held_at(&self, index: usize) -> Option<(usize, SkipCause)> {
        self.held.get(index).copied().flatten()
    }

    /// How the node at `index` ended, if it has.
    #[must_use]
    pub fn ended_at(&self, index: usize) -> Option<Outcome> {
        self.ended.get(index).copied().flatten()
    }
}
