//! `member_dependencies`: the members `name` waits for, through the group's ordering.

use crate::run_core::runs::models::JobGroupContext;
use crate::run_core::runs::types::RunHost;
use std::collections::BTreeSet;

/// The members `name` waits for, through the group's ordering.
pub(crate) fn member_dependencies<'a, H: RunHost>(
    group: &'a JobGroupContext<H>,
    name: &str,
) -> BTreeSet<&'a str> {
    group
        .declaration()
        .map(|declaration| declaration.upstream_jobs(name))
        .unwrap_or_default()
}
