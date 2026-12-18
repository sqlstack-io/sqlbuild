//! The graph a host hands the planner by node index, and the core plan Stage 1 returns.

/// A host's graph by dense node index; the host keeps each index's name and kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Graph {
    /// Each node's distinct upstream nodes, ascending.
    pub upstream: Vec<Vec<usize>>,
    /// Each node's distinct downstream nodes, ascending.
    pub downstream: Vec<Vec<usize>>,
}

impl Graph {
    /// The graph of `upstream`, each node's upstream nodes; repeats are dropped and edges to indexes outside the graph ignored.
    #[must_use]
    pub fn from_upstream(upstream: Vec<Vec<usize>>) -> Self {
        let size: usize = upstream.len();
        let mut upstream = upstream;
        let mut downstream: Vec<Vec<usize>> = vec![Vec::new(); size];
        for (node, producers) in upstream.iter_mut().enumerate() {
            producers.retain(|producer| *producer < size);
            producers.sort_unstable();
            producers.dedup();
            for producer in producers.iter() {
                downstream[*producer].push(node);
            }
        }
        Self {
            upstream,
            downstream,
        }
    }

    /// The number of nodes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.upstream.len()
    }

    /// Whether the graph has no nodes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.upstream.is_empty()
    }
}

/// What Stage 1 decides before the host inspects its warehouse: which nodes a change invalidates and the waves the selected nodes run in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorePlan {
    /// Whether each node is changed or downstream of a changed node, through selected and unselected nodes alike.
    pub invalidated: Vec<bool>,
    /// The selected nodes in dependency waves, each wave ascending.
    pub waves: Vec<Vec<usize>>,
}

/// The selected nodes depend on one another in a cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cycle {
    /// Selected nodes no wave could take, ascending.
    pub unscheduled: Vec<usize>,
}
