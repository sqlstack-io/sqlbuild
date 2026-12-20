//! The cycle a planner can meet and the core plan Stage 1 returns.

/// The selected nodes depend on one another in a cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cycle {
    /// Selected nodes no wave could take, ascending.
    pub unscheduled: Vec<usize>,
}

/// What Stage 1 decides about a host's graph: the order its nodes run in and each node's readers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorePlan<K> {
    /// Every node in dependency order, smallest ready node first.
    pub order: Vec<K>,
    /// Each node's readers, keyed in upstream-row order and then by dependencies never keyed, each list ascending.
    pub downstream: Vec<(K, Vec<K>)>,
}
