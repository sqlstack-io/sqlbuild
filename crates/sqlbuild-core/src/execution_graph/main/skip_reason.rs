//! `skip_reason`: the one wording of why a node does not run.

use crate::execution_graph::models::SkipCause;

/// The graph-id kind of an audit that holds back what is built from the relations it checks.
const AUDIT_KIND: &str = "audit";

/// Why a node held back by `root`, a graph id such as `asset:fetch_orders`, does not run, naming the root without its kind.
#[must_use]
pub fn skip_reason(root: &str, cause: SkipCause) -> String {
    let (kind, root): (&str, &str) = root.split_once(':').unwrap_or(("", root));
    match cause {
        SkipCause::Failed if kind == AUDIT_KIND => format!("audit {root} failed"),
        SkipCause::Failed => format!("upstream {root} failed"),
        SkipCause::NotRun => format!("upstream {root} was not run"),
    }
}
