//! Expand all matched roots together over one direction of an indexed graph.

use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::hash::Hash;

use dagnet_discovery::graph::main::breadth_first_reach::breadth_first_reach;

/// Return keys reached by at least one edge. A matched root can itself be reached from another root.
pub fn selector_closure<'a, K: Eq + Hash>(
    roots: impl IntoIterator<Item = &'a K>,
    rows: &'a [(K, Vec<K>)],
    index: &HashMap<K, usize>,
) -> HashSet<&'a K> {
    let mut reached: HashSet<&K> = HashSet::new();
    let Ok(()) = breadth_first_reach(roots, None, &mut reached, |key| {
        Ok::<_, Infallible>(
            index
                .get(*key)
                .map_or(&[][..], |&row| rows[row].1.as_slice()),
        )
    });
    reached
}
