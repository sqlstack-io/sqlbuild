//! Run facts a host-independent run core reads.

use std::collections::BTreeMap;

/// The `(message, phase)` failure and the warnings a node's finishing fact reports.
pub(crate) type NodeReport = ((Option<String>, Option<String>), Vec<String>);

/// A failed node's error text and failure phase, both `None` once its fact was pruned or when this release can't read it.
pub(crate) type NodeFailure = (Option<String>, Option<String>);

/// Each group node's outcome and the node whose failure skipped it, by node key, as `run_verdict` reads them.
pub(crate) type GroupNodeFacts =
    BTreeMap<String, (crate::run_core::runs::models::NodeOutcome, Option<String>)>;

/// How a group run whose members have all ended ends.
#[derive(Debug)]
pub(crate) enum GroupVerdict {
    /// Someone cancelled the group run.
    Cancelled,
    Failed,
    /// Members were cancelled, and nothing failed: the group ends cancelled, naming them.
    MembersCancelled,
    Warn,
    Success,
}

/// One scheduler event of a listed run, read once for the listing: its type, its run and its payload.
pub(crate) type SchedulerEvent = (String, uuid::Uuid, serde_json::Value);
