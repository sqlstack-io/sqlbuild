//! Heartbeats refresh one instance and fence overdue progress before a later hold can excuse it.

use uuid::Uuid;

use crate::platform::main::work::fail_stalled_work::fail_stalled_work;
use crate::platform::models::LocationHealthReport;
use dagnet_server::changes::models::Change;
use dagnet_server::changes::models::ChangeTopic;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::{ChangeKey, ControlTransaction};

pub(crate) async fn location_heartbeat(
    store: &ControlStore,
    location_id: Uuid,
    report: &LocationHealthReport,
) -> Result<bool, ControlError> {
    #[cfg(test)]
    let clock = dagnet_store::store::testing::database_clock;
    #[cfg(not(test))]
    let clock = || None;
    dagnet_server::platform::main::maintenance::location_heartbeat::location_heartbeat(
        store,
        location_id,
        report,
        clock,
    )
    .await
}

impl dagnet_server::platform::types::HeartbeatReport for LocationHealthReport {
    fn target(&self) -> &str {
        &self.target
    }
    fn session_id(&self) -> Uuid {
        self.session_id
    }
    fn event_id(&self) -> Uuid {
        self.event_id
    }
    fn topic() -> impl serde::Serialize + Send {
        ChangeTopic::LocationHealth
    }
    fn change(&self, location_id: Uuid) -> ChangeKey {
        Change::LocationHealth(location_id, self.target.clone()).into()
    }
    async fn fence_overdue(
        &self,
        transaction: ControlTransaction,
        location_id: Uuid,
    ) -> Result<ControlTransaction, ControlError> {
        let (transaction, _) =
            fail_stalled_work(transaction, Some((location_id, &self.target))).await?;
        Ok(transaction)
    }
}
