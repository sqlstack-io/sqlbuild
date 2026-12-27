use crate::platform::main::health::record_trigger_problem::record_trigger_problem;
use crate::platform::types::PlatformEvent;
use crate::sensors::_helpers::events::conditions::next_event;
use crate::sensors::_helpers::ticks::facts::{definition_fingerprint, record_delivery};
use crate::sensors::_helpers::ticks::work::{read_evaluation_result, request_evaluation_work};
use crate::sensors::models::{SensorDefinition, SensorEvent};
use crate::sensors::types::SensorEvaluationRequest;
use dagnet_server::sensors::models::{
    DueSensor, EventScope, NextEvent, SensorCursor, SensorEvaluationOutcome,
};
use dagnet_server::sensors::types::Sensor;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ChangeKey, ControlTransaction};
use dagnet_store::store::types::Row;
use uuid::Uuid;
impl Sensor for SensorDefinition {
    type Event = SensorEvent;
    fn decode(row: Row) -> Result<DueSensor<Self>, ControlError> {
        crate::snapshots::main::reads::decode_published_row::decode_published_row(row)
    }
    fn trigger_change(id: Uuid) -> ChangeKey {
        dagnet_server::changes::models::Change::Trigger(id).into()
    }
    fn timeout_seconds(&self) -> u32 {
        self.timeout_seconds.get()
    }
    fn listens(&self) -> bool {
        self.when.is_some()
    }
    fn on_resume(&self) -> Option<dagnet_server::scheduler::models::SensorResume> {
        self.on_resume
    }
    fn default_status(&self) -> dagnet_server::scheduler::models::TriggerStatus {
        self.default_status
    }
    async fn backlog(
        &self,
        transaction: ControlTransaction,
        scope: EventScope<'_>,
        cursor: &SensorCursor,
    ) -> Result<
        (
            ControlTransaction,
            dagnet_server::sensors::models::PausedBacklog,
        ),
        ControlError,
    > {
        super::resume::paused_backlog(transaction, scope, (self, cursor)).await
    }
    async fn skip_unordered(
        &self,
        mut transaction: ControlTransaction,
        scope: EventScope<'_>,
    ) -> Result<ControlTransaction, ControlError> {
        use crate::sensors::_helpers::events::sources::deliver_current_source_events;
        use crate::sensors::models::SensorCondition;
        if let Some(
            condition @ (SensorCondition::SourceNewData { .. }
            | SensorCondition::SourceStale { .. }),
        ) = &self.when
        {
            transaction =
                deliver_current_source_events(transaction, scope, &[(scope.trigger_id, condition)])
                    .await?;
        }
        Ok(transaction)
    }
    fn interval(&self) -> chrono::TimeDelta {
        chrono::TimeDelta::seconds(i64::from(self.minimum_interval_seconds.get()))
    }
    fn subject(event: &SensorEvent) -> &str {
        event.id()
    }
    fn fingerprint(&self) -> Result<String, ControlError> {
        definition_fingerprint(self)
    }
    async fn next(
        &self,
        transaction: ControlTransaction,
        scope: EventScope<'_>,
        cursor: &SensorCursor,
    ) -> Result<(ControlTransaction, Option<NextEvent<SensorEvent>>), ControlError> {
        let Some(condition) = &self.when else {
            return Ok((transaction, None));
        };
        let (transaction, event) = next_event(transaction, scope, (condition, cursor)).await?;
        Ok((transaction, Some(event)))
    }
    async fn dispatch(
        mut transaction: ControlTransaction,
        request: &SensorEvaluationRequest,
        rechecked: bool,
    ) -> Result<ControlTransaction, ControlError> {
        if rechecked {
            transaction = record_trigger_problem(
                transaction,
                (
                    PlatformEvent::SensorRechecked {
                        trigger_id: request.trigger_id,
                        snapshot_id: request.snapshot_id,
                        evaluation_id: request.evaluation_id,
                    },
                    None,
                    None,
                ),
            )
            .await?;
        }
        request_evaluation_work(transaction, request).await
    }
    async fn result(
        transaction: ControlTransaction,
        request: &SensorEvaluationRequest,
    ) -> Result<(ControlTransaction, Option<SensorEvaluationOutcome>), ControlError> {
        read_evaluation_result(transaction, request).await
    }
    async fn delivered(
        transaction: ControlTransaction,
        request: &SensorEvaluationRequest,
    ) -> Result<ControlTransaction, ControlError> {
        record_delivery(transaction, request).await
    }
}
