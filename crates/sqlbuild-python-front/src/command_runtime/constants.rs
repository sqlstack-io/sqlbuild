//! Setting names and decision sources the command runtime reads from configuration.

/// Whether failing audits hold nothing back.
pub(crate) const IGNORE_AUDIT_FAILURES: &str = "ignore_audit_failures";
/// Whether builds run SQL unit tests.
pub(crate) const RUN_TESTS: &str = "run_tests";
/// Whether builds create the functions they select or call.
pub(crate) const BUILD_FUNCTIONS: &str = "build_functions";
/// What decided a build switch such as `run_tests` when only `[settings]` sets it.
pub(crate) const PROJECT_SOURCE: &str = "project settings";
