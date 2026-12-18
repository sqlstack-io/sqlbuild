//! Visited nodes kept in first-visit order, and dependency lists kept in insertion order.

use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::hash::Hash;

use crate::graph::types::NodeSet;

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
