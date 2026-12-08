//! Whether two unquoted names written in one dialect resolve to the same warehouse object.

use crate::analysis_route::_helpers::dialects::resolved_names::same_resolved_name;

/// Whether unquoted `left` and `right` name one object in `dialect`; exact without its native module.
#[must_use]
pub fn same_unquoted_name(dialect: Option<&str>, left: &str, right: &str) -> bool {
    same_resolved_name(dialect, (left, false), (right, false))
}
