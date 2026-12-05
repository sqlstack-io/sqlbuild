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
    /// This node did not run on its own account, and downstream nodes do not run either.
    NotRun,
    /// This node was held back for an upstream's sake: its downstream keep that upstream as their root.
    Skipped,
}

/// Whether a node runs, given what its upstream nodes did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Run,
    Skip { root: String, cause: SkipCause },
}

/// Every node a build can run, SQL and Python alike, and every edge between them, `depends_on` included.
#[derive(Debug, Default)]
pub struct ExecutionGraph {
    pub(crate) names: Vec<String>,
    pub(crate) index: HashMap<String, usize>,
    pub(crate) downstream: Vec<Vec<usize>>,
    pub(crate) edges: usize,
}

impl ExecutionGraph {
    /// How many distinct edges the graph holds.
    #[must_use]
    pub fn edge_count(&self) -> usize {
        self.edges
    }
}

/// What a build's completed nodes decided so far: for each node held back, its root and why.
#[derive(Debug)]
pub struct Outcomes {
    pub(crate) held: Vec<Option<(usize, SkipCause)>>,
    /// Nodes visited while holding nodes back, for the guard that bounds the work per completion.
    pub visits: u64,
}

impl Outcomes {
    /// Nothing decided yet, for every node of `graph`.
    #[must_use]
    pub fn for_graph(graph: &ExecutionGraph) -> Self {
        Self { held: vec![None; graph.names.len()], visits: 0 }
    }
}
