/// Whether a job declared in `file` is one `jobpath:<value>` names: declared in that folder below `orchestration/jobs` or in one of its subfolders.
#[must_use]
pub fn in_job_folder(file: &str, value: &str) -> bool {
    crate::job_settings::main::job_folder::job_folder(file).is_some_and(|declared| {
        crate::graph::_helpers::selectors::folder_holds(
            &crate::graph::_helpers::selectors::folder_name(value),
            &declared,
        )
    })
}
