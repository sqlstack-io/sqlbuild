/// The folder below `orchestration/jobs` a job declared in `file` sits in, as `jobpath:` names it; `None` outside it.
pub fn job_folder(file: &str) -> Option<String> {
    crate::graph::_helpers::selectors::job_folder_of(file)
}
