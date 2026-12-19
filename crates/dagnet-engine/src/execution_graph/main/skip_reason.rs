//! `skip_reason`: the one wording of why a node does not run.

use crate::execution_graph::models::SkipCause;

/// Why a node held back by `root`, a graph id such as `asset:fetch_orders`, does not run, naming the root without its kind.
#[must_use]
pub fn skip_reason(root: &str, cause: SkipCause) -> String {
    let (kind, root): (&str, &str) = root.split_once(':').unwrap_or(("", root));
    match (kind, cause) {
        ("audit", SkipCause::Failed) => format!("audit {root} failed"),
        (_, SkipCause::Failed) => format!("upstream {root} failed"),
        (_, SkipCause::NotRun) => format!("upstream {root} was not run"),
    }
}
