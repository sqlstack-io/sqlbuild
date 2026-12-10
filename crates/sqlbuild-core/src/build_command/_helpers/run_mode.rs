//! The run context's mode: which nodes rebuild from scratch, whether SQL unit tests run, and whether the build creates functions.

use crate::build_command::_helpers::text::sanitize;
use crate::build_command::models::RunContextFacts;
use crate::plan_display::main::format_run_tests::format_run_tests;

/// `full_refresh`: `true`, the nodes of the named jobs that rebuild theirs from scratch, or `false`; `run_tests` and `build_functions`: each deciding source with its value, or `on (default)`.
pub(crate) fn run_mode(facts: &RunContextFacts) -> (String, String, String) {
    let full_refresh: String = match facts.full_refresh_jobs.as_slice() {
        _ if facts.full_refresh => true.to_string(),
        [] => false.to_string(),
        [job] => format!("nodes of job {}", sanitize(job)),
        jobs => format!("nodes of jobs {}", sanitize(&jobs.join(", "))),
    };
    let switch = |sources: &[(String, bool)]| -> String {
        if sources.is_empty() {
            "on (default)".to_owned()
        } else {
            sanitize(&format_run_tests(sources))
        }
    };
    (
        full_refresh,
        switch(&facts.run_tests_sources),
        switch(&facts.build_functions_sources),
    )
}
