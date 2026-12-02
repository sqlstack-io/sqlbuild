//! Who can act on a refusal: the project's SQL, a setting, SQLBabel or SQLBuild, or nobody.

use crate::run_on::constants::{DUCKDB_ERROR_CATEGORY, KNOWN_DIFFERENCE_CODE};
use crate::run_on::models::RefusalGroup;

/// A refusal group's section in the summary, in the order the summary prints them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RefusalKind {
    /// The cause names a change to the project's SQL in its help.
    Fix,
    /// A known difference the project can allow in `sqlbuild_project.toml`.
    Allow,
    /// A construct SQLBabel or SQLBuild does not handle yet.
    Gap,
    /// DuckDB failed on converted SQL, or SQLBuild's own comparison holds the construct.
    Internal,
}

/// Every kind, in the order the summary prints its section.
pub(crate) const REFUSAL_KINDS: [RefusalKind; 4] = [
    RefusalKind::Fix,
    RefusalKind::Allow,
    RefusalKind::Gap,
    RefusalKind::Internal,
];

/// The section `group` belongs to.
pub(crate) fn refusal_kind(group: &RefusalGroup) -> RefusalKind {
    let refusal = &group.refusal;
    if refusal.generated || refusal.category == DUCKDB_ERROR_CATEGORY {
        return RefusalKind::Internal;
    }
    if refusal.code.as_deref() == Some(KNOWN_DIFFERENCE_CODE) {
        return RefusalKind::Allow;
    }
    if refusal.help.is_some() {
        return RefusalKind::Fix;
    }
    RefusalKind::Gap
}
