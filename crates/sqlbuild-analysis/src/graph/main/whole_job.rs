/// Whether `token` selects whole jobs: `job:<name>`, `jobpath:<path>`, or a bare name that `only_a_job` says names only a job.
pub fn whole_job(token: &str, only_a_job: impl Fn(&str) -> bool) -> bool {
    crate::graph::_helpers::selectors::whole_job(token, only_a_job)
}
