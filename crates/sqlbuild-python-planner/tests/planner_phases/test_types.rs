//! Cases and fixtures of the planner phase contracts.

use std::path::PathBuf;

/// A marker path under the system temporary directory, removed when dropped.
pub(crate) struct Scratch(pub(crate) PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub(crate) struct PlanStepStopTestCase {
    pub(crate) description: &'static str,
    /// The stop marker the plan holds while the step starts.
    pub(crate) marker: Option<PathBuf>,
    pub(crate) expected_ran: bool,
}

pub(crate) struct GroupStopTestCase {
    pub(crate) description: &'static str,
    pub(crate) expected_stopped_after_member: bool,
    pub(crate) expected_stopped_after_group: bool,
}
