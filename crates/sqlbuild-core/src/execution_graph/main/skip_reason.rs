//! `skip_reason`: the one wording of why a node does not run.

use crate::execution_graph::models::SkipCause;

/// Why a node held back by the node named `root` does not run.
#[must_use]
pub fn skip_reason(root: &str, cause: SkipCause) -> String {
    match cause {
        SkipCause::Failed => format!("upstream {root} failed"),
        SkipCause::NotRun => format!("upstream {root} was not run"),
    }
}
