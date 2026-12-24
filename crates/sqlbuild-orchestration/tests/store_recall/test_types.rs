//! Expected Recall storage outcomes for both supported databases.

use crate::control_store::tests::store_test_types::Backend;
use dagnet_store::store::models::Parameter;

pub(crate) struct RecallTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_event_ids: Vec<&'static str>,
}

pub(crate) struct RecallViewTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_complete: i64,
}

pub(crate) struct CommitCancellationTestCase {
    pub(crate) description: &'static str,
    pub(crate) expected_body: &'static [u8],
}

pub(crate) struct ScopedStatementsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The run's statements: id, resource name and outcome, by id.
    pub(crate) expected_statements: &'static [(&'static str, &'static str, &'static str)],
}

pub(crate) struct StatementPlanTestCase {
    pub(crate) description: &'static str,
    /// One query of the run statements read, and its parameters over the fixture.
    pub(crate) sql: fn() -> String,
    pub(crate) parameters: fn() -> Vec<Parameter>,
    /// The tables its plan reads whole: none.
    pub(crate) expected_scanned: &'static [&'static str],
}

/// The statement list read whole, again from its cursor, after a completion, and one statement a page.
pub(crate) struct StatementCursorTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_whole: usize,
    pub(crate) expected_unchanged: usize,
    /// The statements listed after a completion arrives: id and outcome.
    pub(crate) expected_changed: &'static [(&'static str, &'static str)],
    pub(crate) expected_pages: usize,
}

/// A large run's statement list: its pages, and the most statements and table rows each read may cost.
pub(crate) struct LargeRunReadTestCase {
    pub(crate) description: &'static str,
    pub(crate) statements: usize,
    pub(crate) expected_pages: [usize; 3],
    pub(crate) max_store_statements: usize,
    pub(crate) max_rows_first_page: f64,
    pub(crate) max_rows_new_events: f64,
}

/// A page read held after taking its snapshot while a statement completes, and a request for the same page meanwhile.
pub(crate) struct SharedPageTestCase {
    pub(crate) description: &'static str,
    /// The statement of the run's worker session whose outcome is read, after `#` in its ID.
    pub(crate) statement: &'static str,
    pub(crate) expected_held_outcome: &'static str,
    pub(crate) expected_later_outcome: &'static str,
}
