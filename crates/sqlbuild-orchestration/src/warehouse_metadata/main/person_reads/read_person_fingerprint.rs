//! Read one exact latest build through the node/destination index, never infer live state.

use uuid::Uuid;

use crate::authorization::models::Action;
use crate::authorization::types::PermissionScope;
use crate::warehouse_metadata::_helpers::fingerprint_reads::latest_fingerprint;
use crate::warehouse_metadata::models::{FingerprintObservation, FingerprintQuery};
use dagnet_auth::access::main::decisions::begin_authorized::begin_authorized;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;

pub async fn read_person_fingerprint(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (location_id, target, options): (Uuid, &str, &FingerprintQuery),
    default_role: DefaultRole,
) -> Result<Option<FingerprintObservation>, ControlError> {
    let (transaction, _) = begin_authorized(
        (store, TransactionMode::Read),
        credentials,
        &PermissionScope {
            action: Action::View,
            location_id: Some(location_id),
            target: Some(target.into()),
            nodes: [format!("{}:{}", options.node_type, options.node_name)].into(),
        },
        default_role,
    )
    .await?;
    let (transaction, evidence) =
        latest_fingerprint(transaction, (location_id, target, options)).await?;
    commit(transaction).await?;
    Ok(evidence.map(|(record, _, _)| record))
}
