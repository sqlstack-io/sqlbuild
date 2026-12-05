/// The folder below `orchestration/jobs` a job declared in `file` sits in, as `jobpath:` names it, empty at its
/// top; `None` for a file outside it, such as a job group's.
pub fn job_folder(file: &str) -> Option<String> {
    crate::graph::_helpers::selectors::job_folder_of(file)
}
