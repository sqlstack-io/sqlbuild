//! Fixed liveness operations. Callers cannot open a transaction or submit arbitrary SQL.

use crate::runs::main::execution::refresh_claim::refresh_claim;

use dagnet_server::health::models::ServerHealth;

use crate::lost_runs::models::StaleClaimTimeout;
use crate::worker::models::HeartbeatResponse;
use dagnet_control::scheduler::main::renew_lease::renew_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;

#[derive(Clone, Debug)]
pub struct Liveness {
    store: ControlStore,
    reads: ControlStore,
}

impl From<&ControlStore> for Liveness {
    fn from(store: &ControlStore) -> Self {
        Self::from(store.clone())
    }
}

impl From<ControlStore> for Liveness {
    fn from(store: ControlStore) -> Self {
        Self {
            reads: store.clone(),
            store,
        }
    }
}

impl Liveness {
    pub(crate) fn server(store: &ControlStore) -> Self {
        Self {
            store: store.clone(),
            reads: crate::liveness::main::_probe::reserved_reads(store),
        }
    }

    /// Follow the server's current login options when reconnecting after a URL rotation.
    fn reads(&self) -> &ControlStore {
        if let (ControlStore::Postgres(pool), ControlStore::Postgres(reads)) =
            (&self.store, &self.reads)
            && !std::sync::Arc::ptr_eq(&pool.connect_options(), &reads.connect_options())
        {
            reads.set_connect_options((*pool.connect_options()).clone());
        }
        &self.reads
    }

    /// Renew on the store's dedicated lease session, never behind the control writer.
    pub(crate) async fn renew(
        &self,
        lease: &SchedulerLease,
    ) -> Result<SchedulerLease, ControlError> {
        renew_lease(&self.store, lease).await
    }

    pub(crate) async fn started(
        &self,
        claim: (Uuid, Uuid),
        event_id: Uuid,
    ) -> Result<bool, ControlError> {
        ControlStore::answered_within(
            dagnet_server::health::constants::HEALTH_PROBE_ANSWER_LIMIT,
            crate::runs::main::execution::record_start::record_start(self.reads(), claim, event_id),
        )
        .await
    }

    pub(crate) async fn heartbeat(
        &self,
        claim: (Uuid, Uuid),
        limit: StaleClaimTimeout,
    ) -> Result<HeartbeatResponse, ControlError> {
        ControlStore::answered_within(
            dagnet_server::health::constants::HEALTH_PROBE_ANSWER_LIMIT,
            refresh_claim((&self.store, self.reads()), claim, limit),
        )
        .await
    }
}
impl dagnet_server::health::types::ControlProbe for Liveness {
    fn attach(&self, health: &ServerHealth) {
        health.attach_store(&self.store);
    }
    async fn locations(
        &self,
    ) -> Result<Vec<dagnet_server::health::models::StoredLocationReport>, ControlError> {
        ControlStore::answered_within(
            dagnet_server::health::constants::HEALTH_PROBE_ANSWER_LIMIT,
            dagnet_server::health::main::active_locations::active_locations(self.reads()),
        )
        .await
    }
    async fn diagnose(&self, health: &ServerHealth) {
        dagnet_server::health::main::diagnose_pool_wait::diagnose_pool_wait(&self.store, health)
            .await;
    }
}
impl dagnet_server::api::types::WorkerTokenRead for Liveness {
    async fn authenticate(
        &self,
        token: &str,
    ) -> Result<Option<dagnet_auth::credentials::models::TokenIdentity>, ControlError> {
        dagnet_auth::credentials::main::tokens::authenticate_token::authenticate_token(
            self.reads(),
            token,
        )
        .await
    }
}
