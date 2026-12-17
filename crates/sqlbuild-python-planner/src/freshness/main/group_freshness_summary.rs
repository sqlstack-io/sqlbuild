//! The source freshness checks of one call's group members as one log line.

use pyo3::prelude::PyResult;
use sqlbuild_python_project::group_plan::main::group_shared::group_shared;

use crate::freshness::models::GroupFreshnessChecks;

/// The line reporting every source freshness check the `members` of the running group plan call made, or `None` when they made none.
pub fn group_freshness_summary(members: usize) -> PyResult<Option<String>> {
    let checks = group_shared(
        |_: &GroupFreshnessChecks| true,
        || Ok(GroupFreshnessChecks::default()),
    )?;
    let count: usize = checks.checks.get();
    Ok((count > 0).then(|| {
        format!(
            "Source freshness  {count} checks of {} sources for {members} group members, {} unknown\n",
            checks.sources.borrow().len(),
            checks.unknown.get()
        )
    }))
}
