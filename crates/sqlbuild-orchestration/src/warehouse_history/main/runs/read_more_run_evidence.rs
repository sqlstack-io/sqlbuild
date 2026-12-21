//! A later part of an audited run read, such as a download's next batch, authorized again and not audited again.

use uuid::Uuid;

use crate::authorization::models::Action;
use crate::warehouse_history::_helpers::run_recall::run_read;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlStore, ControlTransaction};

/// `None` when the run is gone; a person who lost the permission is refused and audited, as on the first read.
pub(crate) async fn read_more_run_evidence<T>(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (run, default_role, action): ((Uuid, &str, Uuid), DefaultRole, Action),
    read: impl AsyncFnOnce(ControlTransaction) -> Result<(ControlTransaction, T), ControlError>,
) -> Result<Option<T>, ControlError> {
    run_read(
        store,
        credentials,
        (run, default_role, Some(action)),
        async |transaction, _| read(transaction).await,
    )
    .await
}
