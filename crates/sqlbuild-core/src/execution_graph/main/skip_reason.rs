//! `skip_reason`: the one wording of why a node does not run.

use crate::execution_graph::models::SkipCause;

/// Why a node held back by `root`, a graph id such as `asset:fetch_orders`, does not run, naming the root without its kind.
#[must_use]
pub fn skip_reason(root: &str, cause: SkipCause) -> String {
    let root: &str = root.split_once(':').map_or(root, |(_, name)| name);
    match cause {
        SkipCause::Failed => format!("upstream {root} failed"),
        SkipCause::NotRun => format!("upstream {root} was not run"),
    }
}
