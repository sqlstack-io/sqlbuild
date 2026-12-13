//! Who can act on a refusal: the project's SQL, a setting, SQLBabel or SQLBuild, or nobody.

use crate::cli_text::models::CliStyle;
use crate::run_on::constants::{
    DUCKDB_ERROR_CATEGORY, FIXABLE_LABEL, KNOWN_DIFFERENCE_CODE, NEEDS_TOOLS_LABEL,
};
use crate::run_on::models::{LocalRefusal, RunOnDecision};

/// A refusal group's section in the summary, in the order the summary prints them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RefusalKind {
    /// The cause names a change to the project's SQL in its help.
    Fix,
    /// A known difference the project can allow in `sqlbuild_project.toml`.
    Allow,
    /// A construct SQLBabel or SQLBuild does not handle yet.
    Gap,
    /// SQLBuild's own comparison holds the construct.
    Internal,
    /// DuckDB failed internally on converted SQL: a defect, not a construct to change.
    Defect,
}

/// Every kind, in the order the summary prints its section.
pub(crate) const REFUSAL_KINDS: [RefusalKind; 5] = [
    RefusalKind::Fix,
    RefusalKind::Allow,
    RefusalKind::Gap,
    RefusalKind::Internal,
    RefusalKind::Defect,
];

/// The section `refusal` belongs to.
pub(crate) fn refusal_kind(refusal: &LocalRefusal) -> RefusalKind {
    if refusal.category == DUCKDB_ERROR_CATEGORY {
        return RefusalKind::Defect;
    }
    if refusal.generated {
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

/// Whether the project can act on every cause that keeps `decision` off DuckDB.
fn project_can_fix(decision: &RunOnDecision) -> bool {
    decision
        .refusals
        .iter()
        .all(|refusal| matches!(refusal_kind(refusal), RefusalKind::Fix | RefusalKind::Allow))
}

/// `fixable in your project: N · needs SQLBabel or SQLBuild: M` over the refused items.
pub(crate) fn split_line(refused: &[&RunOnDecision], style: CliStyle) -> String {
    let fixable: usize = refused
        .iter()
        .filter(|decision| project_can_fix(decision))
        .count();
    format!(
        "  {FIXABLE_LABEL}: {fixable}{}",
        style.muted(&format!(
            " \u{00b7} {NEEDS_TOOLS_LABEL}: {}",
            refused.len() - fixable
        ))
    )
}
