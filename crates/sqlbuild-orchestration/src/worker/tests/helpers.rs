//! Run changes for outbox tests.

use crate::runs::models::RunChange;
use dagnet_server::runs::models::NodeOutcome;

/// A finished check with `outcome`, all under one check key.
pub(super) fn finished(outcome: NodeOutcome) -> RunChange {
    RunChange::CheckFinished {
        node_key: "audit:orders_positive".into(),
        outcome,
    }
}
