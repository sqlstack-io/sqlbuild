//! Cases for a control database that stops answering.

use std::time::Duration;

use dagnet_store::causes::models::ControlCauseCase;
use dagnet_store::store::models::TransactionMode;

#[derive(Debug)]
pub(super) struct SilentStatementTestCase {
    pub(super) description: &'static str,
    pub(super) mode: TransactionMode,
    /// Whether the statement failed in time, as a lost connection the server waits out.
    pub(super) expected_failure: Result<Option<(bool, bool)>, ()>,
}

#[derive(Debug)]
pub(super) struct SilentProbeTestCase {
    pub(super) description: &'static str,
    pub(super) expected_cause: Option<ControlCauseCase>,
}

#[derive(Debug)]
pub(super) struct SlowSetupTestCase {
    pub(super) description: &'static str,
    /// A wait shorter than any migration statement takes.
    pub(super) deadline: Duration,
    pub(super) expected_schema_versions: usize,
}
