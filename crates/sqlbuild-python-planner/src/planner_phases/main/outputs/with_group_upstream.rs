//! Plan one member of a group, counting what the members it waits for build as built.

use std::collections::BTreeSet;

use crate::planner_phases::_helpers::outputs::group_upstream::with_upstream;

/// Run `run`, a group member's plan, with `upstream`, the `kind:name` keys the members it waits for build, counted as built.
#[inline]
pub fn with_group_upstream<T>(upstream: BTreeSet<String>, run: impl FnOnce() -> T) -> T {
    with_upstream(upstream, run)
}
