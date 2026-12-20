use crate::plan::tests::test_types::Upstream;
use dagnet_discovery::graph::models::Graph;

/// The graph of `upstream` rows.
pub(crate) fn graph(upstream: Upstream) -> Graph {
    Graph::from_upstream(upstream.iter().map(|nodes| nodes.to_vec()).collect())
}

/// 0 and 3 are roots; 1 reads 3, 2 reads 0, 4 reads 2 and 1, 5 stands alone.
pub(crate) const PROJECT: Upstream = &[&[], &[3], &[0], &[], &[2, 1], &[]];
