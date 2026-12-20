//! The test host publishes snapshots only. It has no notification subscribers.

use dagnet_store::store::models::{ResolvedChanges, StoreHost};

pub(super) const ASSET: &str = "asset";

pub(super) const OPENAPI_FLAG: &str = "--openapi";

pub(super) const HOST: StoreHost = StoreHost {
    prefix: "dgn_",
    writer_lock: (i32::from_be_bytes(*b"dgn_"), 1),
    resolve: |transaction, _| {
        Box::pin(async move { Ok((transaction, ResolvedChanges::default())) })
    },
    log_long_hold: |_, _, _| {},
    stop_over_budget: |_| true,
    log_line: |_| {},
};
