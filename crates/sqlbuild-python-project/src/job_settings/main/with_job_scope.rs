//! Run one command with jobs selectable from `project_dir`, restoring the enclosing scope after.

use crate::job_settings::_helpers::job_catalog;
use std::path::PathBuf;

/// Run one command with jobs selectable from `project_dir`, restoring the enclosing scope after; a command that `builds` refuses clone jobs.
#[inline]
pub fn with_job_scope<T>(
    (project_dir, selected_target, builds): (PathBuf, Option<String>, bool),
    run: impl FnOnce() -> T,
) -> T {
    job_catalog::with_job_scope((project_dir, selected_target, builds), run)
}
