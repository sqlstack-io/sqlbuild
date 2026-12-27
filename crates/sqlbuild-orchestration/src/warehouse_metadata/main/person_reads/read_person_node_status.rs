//! One authorized current node, its declared columns and description, one physical observation and one latest build; never warehouse polling.

use uuid::Uuid;

use crate::authorization::models::Action;
use crate::authorization::types::PermissionScope;
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::warehouse_metadata::_helpers::fingerprint_reads::latest_fingerprint;
use crate::warehouse_metadata::_helpers::node_status::{
    destination, node_declared_columns, node_definition_evidence, physical_evidence,
};
use crate::warehouse_metadata::models::{
    DefinitionEvidence, NodeStatus, NodeStatusQuery, PhysicalEvidence, SourceDataStatus,
};
use dagnet_auth::access::main::decisions::begin_authorized::begin_authorized;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::snapshots::main::read_current_record::read_current_record;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;

pub async fn read_person_node_status(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (location_id, target, options): (Uuid, &str, &NodeStatusQuery),
    default_role: DefaultRole,
) -> Result<Option<NodeStatus>, ControlError> {
    let (transaction, _) = begin_authorized(
        (store, TransactionMode::Read),
        credentials,
        &PermissionScope {
            action: Action::View,
            location_id: Some(location_id),
            target: Some(target.into()),
            nodes: [options.node_key.clone()].into(),
        },
        default_role,
    )
    .await?;
    if options.node_key.trim().is_empty() {
        return Err(ControlError::Invalid(
            "node status requires an exact node key".into(),
        ));
    }
    let (transaction, snapshot) = read_current_record(transaction, (location_id, target)).await?;
    let Some(snapshot) = snapshot else {
        commit(transaction).await?;
        return Ok(None);
    };
    let (mut transaction, mut nodes) = read_snapshot_nodes(
        transaction,
        snapshot.snapshot_id,
        &[options.node_key.clone()].into(),
    )
    .await?;
    let Some(node) = nodes.remove(&options.node_key) else {
        commit(transaction).await?;
        return Ok(None);
    };
    let mut build = None;
    let physical = if let Some(destination) = destination(&node) {
        let physical = if matches!(node.kind.as_str(), "model" | "seed") {
            let physical;
            (transaction, physical) =
                physical_evidence(transaction, (location_id, target, &destination)).await?;
            physical
        } else {
            PhysicalEvidence::Unavailable {
                reason: "node is not a physical relation".into(),
            }
        };
        (transaction, build) =
            latest_fingerprint(transaction, (location_id, target, &destination)).await?;
        physical
    } else {
        PhysicalEvidence::Unavailable {
            reason: "node has no physical relation destination".into(),
        }
    };
    let definition: DefinitionEvidence;
    (transaction, definition) =
        node_definition_evidence(transaction, &node, build.as_ref()).await?;
    let (declared_columns, description);
    (transaction, declared_columns, description) = node_declared_columns(
        transaction,
        snapshot.snapshot_id,
        (&options.node_key, &node),
    )
    .await?;
    let status = NodeStatus {
        snapshot_id: snapshot.snapshot_id,
        node_key: options.node_key.clone(),
        physical,
        definition,
        build: build.map(|(record, _, _)| record),
        source_data: SourceDataStatus::Unknown {
            reason: "consumed-input provenance is not recorded".into(),
        },
        declared_columns,
        description,
    };
    commit(transaction).await?;
    Ok(Some(status))
}
