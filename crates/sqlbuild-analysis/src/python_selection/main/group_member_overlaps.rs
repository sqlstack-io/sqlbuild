//! Find the nodes that more than one member of a job group builds, with the written selector terms that reach each one.

use std::collections::BTreeMap;

use crate::python_selection::_helpers::group_members::{
    Member, overlap_lines, shared_builders, unmanaged_sources,
};
use crate::python_selection::constants::OVERLAP_HINT;
use crate::python_selection::models::{PythonSelectionGraph, SelectionContext, SqlSelectionGraph};

/// One line per node two or more `members` build, then the fix; `None` when each node has one builder.
pub fn group_member_overlaps(
    (sql, python): (SqlSelectionGraph<'_>, &PythonSelectionGraph),
    group: &str,
    members: &[Member],
    inherited: &BTreeMap<(String, String), String>,
) -> Option<String> {
    let context = SelectionContext::new(sql, python);
    let unmanaged = unmanaged_sources(context.sql.sources);
    let builders = shared_builders(&context, &unmanaged, members);
    if builders.is_empty() {
        return None;
    }
    let mut lines = overlap_lines(
        &context,
        (&unmanaged, inherited),
        (group, members),
        &builders,
    );
    lines.push(OVERLAP_HINT.to_owned());
    Some(lines.join("\n"))
}
