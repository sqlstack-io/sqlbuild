//! Visited nodes kept in first-visit order, and dependency lists kept in insertion order.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::convert::Infallible;
use std::hash::Hash;

use crate::graph::types::NodeSet;

/// One compiled resource, asset or check with the qualified keys it reads.
#[derive(Debug)]
pub struct DependencyNode<'a> {
    pub kind: &'a str,
    pub name: &'a str,
    pub deps: BTreeSet<String>,
}

impl<'a> DependencyNode<'a> {
    /// The identity used in snapshot edges, including when two kinds share a name.
    #[must_use]
    pub fn key(&self) -> String {
        format!("{}:{}", self.kind, self.name)
    }

    /// Merge host and asset edges by qualified name without losing isolated nodes.
    #[must_use]
    pub fn merged(nodes: impl IntoIterator<Item = Self>) -> BTreeMap<String, BTreeSet<String>> {
        let mut deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for node in nodes {
            match deps.entry(node.key()) {
                std::collections::btree_map::Entry::Vacant(entry) => {
                    entry.insert(node.deps);
                }
                std::collections::btree_map::Entry::Occupied(mut entry) => {
                    entry.get_mut().extend(node.deps)
                }
            }
        }
        deps
    }
}

/// Distinct nodes in the order a walk first recorded them.
#[derive(Debug, Clone)]
pub struct VisitOrder<K> {
    /// The recorded nodes, first visit first.
    pub order: Vec<K>,
    seen: HashSet<K>,
}

impl<K> Default for VisitOrder<K> {
    fn default() -> Self {
        Self {
            order: Vec::new(),
            seen: HashSet::new(),
        }
    }
}

impl<K: Eq + Hash + Clone> NodeSet<K> for VisitOrder<K> {
    type Error = Infallible;

    fn insert_new(&mut self, key: &K) -> Result<bool, Infallible> {
        if !self.seen.insert(key.clone()) {
            return Ok(false);
        }
        self.order.push(key.clone());
        Ok(true)
    }

    fn holds(&self, key: &K) -> Result<bool, Infallible> {
        Ok(self.seen.contains(key))
    }
}

/// Dependency lists keyed in insertion order, each key once, with an index to find a key's list.
#[derive(Debug, Clone)]
pub struct OrderedEdges<K> {
    /// Each key and its list, first-inserted key first.
    pub entries: Vec<(K, Vec<K>)>,
    /// Each key's position in `entries`.
    pub index: HashMap<K, usize>,
}

impl<K> Default for OrderedEdges<K> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            index: HashMap::new(),
        }
    }
}

impl<K: Eq + Hash + Clone> OrderedEdges<K> {
    /// The list stored for `key`, appended empty in insertion order when the key is new.
    pub fn list(&mut self, key: &K) -> &mut Vec<K> {
        let position: usize = match self.index.get(key) {
            Some(&position) => position,
            None => {
                self.entries.push((key.clone(), Vec::new()));
                self.index.insert(key.clone(), self.entries.len() - 1);
                self.entries.len() - 1
            }
        };
        &mut self.entries[position].1
    }

    /// The list already stored for `key`, without inserting a missing key.
    #[must_use]
    pub fn get(&self, key: &K) -> Option<&Vec<K>> {
        self.index
            .get(key)
            .map(|&position| &self.entries[position].1)
    }
}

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

/// A dense graph with a reversible mapping between host keys and node indices.
#[derive(Debug)]
pub struct KeyedGraph<K> {
    /// Dependencies by node index.
    pub graph: Graph,
    /// Keys in first-seen order.
    pub keys: Vec<K>,
    /// Each key's position in `keys`.
    pub index: HashMap<K, usize>,
}

impl<K: Eq + Hash + Clone> KeyedGraph<K> {
    /// Number each producer and then its readers, combining repeated rows.
    #[must_use]
    pub fn from_downstream(downstream: &[(K, Vec<K>)]) -> Self {
        let mut keys: Vec<K> = Vec::new();
        let mut index: HashMap<K, usize> = HashMap::new();
        for key in downstream
            .iter()
            .flat_map(|(key, readers)| std::iter::once(key).chain(readers))
        {
            if !index.contains_key(key) {
                index.insert(key.clone(), keys.len());
                keys.push(key.clone());
            }
        }
        let mut upstream = vec![Vec::new(); keys.len()];
        for (key, readers) in downstream {
            for reader in readers {
                upstream[index[reader]].push(index[key]);
            }
        }
        Self {
            graph: Graph::from_upstream(upstream),
            keys,
            index,
        }
    }
}
