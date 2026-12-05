use crate::graph::_helpers::selectors::{folder_holds, folder_name, job_folder_of};

/// Whether a job declared in `file` is one `jobpath:<value>` names: declared in that folder below `orchestration/jobs` or in one of its subfolders.
#[must_use]
pub fn in_job_folder(file: &str, value: &str) -> bool {
    job_folder_of(file).is_some_and(|declared| folder_holds(&folder_name(value), &declared))
}
