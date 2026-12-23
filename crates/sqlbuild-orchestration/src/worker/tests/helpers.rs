//! Run changes for outbox tests.

use crate::run_core::runs::models::NodeOutcome;
use crate::runs::models::RunChange;

/// A finished check with `outcome`, all under one check key.
pub(super) fn finished(outcome: NodeOutcome) -> RunChange {
    RunChange::CheckFinished {
        node_key: "audit:orders_positive".into(),
        outcome,
    }
}
