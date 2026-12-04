//! Run one command with only one job declared, as its frozen run pins it.

use crate::job_settings::_helpers::job_catalog;
use crate::job_settings::models::FrozenJob;
use std::path::PathBuf;

/// Run one command with only `job` declared, as its frozen run pins it: its nodes and settings, with the selectors its snapshot recorded deciding the functions that take them.
#[inline]
pub fn with_frozen_job<T>(
    directory: (PathBuf, Option<String>),
    frozen: FrozenJob,
    run: impl FnOnce() -> T,
) -> T {
    job_catalog::with_frozen_job(directory, frozen, run)
}
