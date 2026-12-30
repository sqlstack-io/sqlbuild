//! What a run's failure event tests report and compare: the nodes a worker finished and the event's parts.

use crate::runs::models::RunFailurePhase;

/// A node the worker reports finished: its key, outcome and failure phase.
pub(crate) type ReportedNode = (
    &'static str,
    dagnet_server::runs::models::NodeOutcome,
    Option<&'static str>,
);

/// The parts of a `run_failed` event a test compares; node links are relative to the run's page.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RunFailureSummary {
    pub(crate) links_to_run: bool,
    /// The first failed node's phase, link and output link.
    pub(crate) first_node: Option<(Option<String>, Option<String>, Option<String>)>,
    /// The first failed audit's name, SQLSTATE and message.
    pub(crate) first_audit: Option<(String, Option<String>, Option<String>)>,
    pub(crate) failed_audit_count: i64,
    pub(crate) succeeded_node_count: i64,
    /// Why the run failed outside any node: where, its message and the help its worker sent.
    pub(crate) error: Option<(RunFailurePhase, Option<String>, Option<String>)>,
}
