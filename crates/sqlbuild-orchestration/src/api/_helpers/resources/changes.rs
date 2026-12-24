//! Scoped invalidations, not a replayable event log or a second source of application data.

use uuid::Uuid;

use crate::authorization::main::decisions::person_holds_target::person_holds_target;
use crate::authorization::models::Action;
use crate::node_states::models::NodeStateCache;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::authorize_listing::authorize_listing;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::changes::models::ChangeTopic;
use dagnet_server::node_states::main::watch_node_states::watch_node_states;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlStore, ControlTransaction};

impl dagnet_server::api::types::ChangeWatch for crate::node_states::models::NodeStatesWatch {
    type Topic = ChangeTopic;
    type Cache = NodeStateCache;
    async fn watch(
        cache: &Self::Cache,
        scope: (Uuid, &str),
    ) -> Result<
        (
            tokio::sync::broadcast::Receiver<dagnet_server::api::models::NodeStatusUpdate>,
            Self,
        ),
        ControlError,
    > {
        let (updates, watch) = watch_node_states(cache, scope).await?;
        Ok((
            updates,
            crate::node_states::models::NodeStatesWatch { _held: watch },
        ))
    }
    async fn authorize_listing(
        transaction: ControlTransaction,
        credentials: (&AuditContext, Uuid),
        scope: (Uuid, &str),
        role: DefaultRole,
    ) -> Result<ControlTransaction, ControlError> {
        let (transaction, _) = authorize_listing::<crate::authorization::models::Action>(
            transaction,
            credentials,
            scope,
            role,
        )
        .await?;
        Ok(transaction)
    }
    fn visible_topic(topic: ChangeTopic, location_id: Uuid, person: bool) -> Option<String> {
        let people_only = matches!(
            topic,
            ChangeTopic::LocationHealth | ChangeTopic::WarehouseSync
        );
        let locations_only = topic == ChangeTopic::LocationWork;
        if (person && locations_only) || (!person && people_only) {
            return None;
        }
        match topic {
            ChangeTopic::Runs => Some("runs".into()),
            ChangeTopic::Run(id) => Some(format!("run:{id}")),
            ChangeTopic::Ticks => Some("ticks".into()),
            ChangeTopic::Snapshot => Some(format!("snapshot:{location_id}")),
            ChangeTopic::LocationHealth => Some(format!("location_health:{location_id}")),
            ChangeTopic::WarehouseSync => Some(format!("warehouse_sync:{location_id}")),
            ChangeTopic::LocationWork => Some("location_work".into()),
            ChangeTopic::NodeStatus => None,
        }
    }
    async fn holds_view(
        store: &ControlStore,
        principal: Uuid,
        (location_id, target): (Uuid, &str),
        role: DefaultRole,
    ) -> Result<bool, ControlError> {
        person_holds_target(store, principal, (Action::View, location_id, target), role).await
    }
}
