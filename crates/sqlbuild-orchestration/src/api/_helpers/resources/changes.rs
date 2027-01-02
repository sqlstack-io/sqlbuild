//! Scoped invalidations, not a replayable event log or a second source of application data.

use serde_json::Value;
use tokio::sync::broadcast::Receiver;
use uuid::Uuid;

use crate::authorization::models::Action;
use crate::node_states::types::NodeStateCache;
use crate::runs::_helpers::lifecycle::withheld_vars::shown_run;
use crate::runs::models::{RunRecord, SqlRunHost};
use crate::snapshots::main::write_sets::holds_on_current_nodes::holds_on_current_nodes;
use dagnet_server::api::models::ChangeMessage;
use dagnet_server::node_states::main::shared_run_delta::shared_run_delta;
use dagnet_server::runs::main::history::run_delta::run_delta;
use dagnet_server::runs::models::RunView;
use dagnet_store::store::main::{begin::begin, commit::commit};
use dagnet_store::store::models::TransactionMode;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::authorize_listing::authorize_listing;
use dagnet_server::access::main::person_holds_target::person_holds_target;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::changes::main::visible_topic::visible_topic;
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
        visible_topic(topic, location_id, person)
    }
    /// Subscribers of a target share one read of the changed run; each reader's copy then withholds `--vars` values as their run listing does.
    async fn run_delta(
        &self,
        store: &ControlStore,
        (principal, _): (Uuid, DefaultRole),
        scope: (Uuid, &str),
        run: (Uuid, &Receiver<ChangeMessage<ChangeTopic>>, &RunView),
    ) -> Result<Option<Value>, ControlError> {
        let invalid = |error: serde_json::Error| ControlError::Invalid(error.to_string());
        let mut delta = shared_run_delta(&self._held, run, async {
            let transaction = begin(store, TransactionMode::Read).await?;
            let (transaction, runs, mut delta) =
                run_delta::<SqlRunHost>(transaction, scope, run.0, run.2).await?;
            commit(transaction).await?;
            delta["runs"] = serde_json::to_value(runs).map_err(invalid)?;
            Ok(delta)
        })
        .await?;
        let runs: Vec<RunRecord> = serde_json::from_value(delta["runs"].take()).map_err(invalid)?;
        let transaction = begin(store, TransactionMode::Read).await?;
        let (transaction, values) =
            holds_on_current_nodes(transaction, principal, (Action::ViewSql, scope.0, scope.1))
                .await?;
        commit(transaction).await?;
        let runs: Vec<RunRecord> = runs.into_iter().map(|run| shown_run(run, values)).collect();
        delta["runs"] = serde_json::to_value(runs).map_err(invalid)?;
        Ok(Some(delta))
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
