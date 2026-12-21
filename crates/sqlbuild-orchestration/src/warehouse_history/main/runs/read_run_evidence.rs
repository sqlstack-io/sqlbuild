//! A run read that needs an evidence permission, authorized and audited in one transaction (once per `repeat` window when given), for other domains.

use std::time::Duration;

use serde_json::Value;
use uuid::Uuid;

use crate::authorization::models::Action;
use crate::warehouse_history::_helpers::run_recall::{RunRecallScope, sensitive_run_read};
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlStore, ControlTransaction};

/// `None` when the run is not in the location and target, as `sensitive_run_read` decides.
pub(crate) async fn read_run_evidence<T>(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    run: ((Uuid, &str, Uuid), DefaultRole, Action),
    read: (
        (
            &str,
            impl AsyncFnOnce(
                ControlTransaction,
                &RunRecallScope,
            ) -> Result<(ControlTransaction, T), ControlError>,
            impl FnOnce(&T) -> Value,
        ),
        Option<Duration>,
    ),
) -> Result<Option<T>, ControlError> {
    sensitive_run_read(store, credentials, run, read).await
}
