use crate::sensors::models::{
    DueSensor, EventScope, NextEvent, SensorCursor, SensorEvaluationFact, SensorEvaluationOutcome,
    SensorEvaluationRequest,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ChangeKey, ControlTransaction};
use dagnet_store::store::types::Row;
use serde::{Serialize, de::DeserializeOwned};
use uuid::Uuid;
pub type SensorPage<E> = Result<(ControlTransaction, Option<NextEvent<E>>), ControlError>;
pub type Evaluation<D> = SensorEvaluationRequest<D, <D as Sensor>::Event>;
pub type LastAttempt<D> = Result<
    (
        SensorEvaluationFact<D, <D as Sensor>::Event>,
        Option<String>,
    ),
    String,
>;
/// Bind a published condition and its event sources to the scheduler's durable tick protocol.
pub trait Sensor: Clone + Eq + Serialize + DeserializeOwned + Send + Sync + 'static {
    type Event: Clone + Eq + Serialize + DeserializeOwned + Send + Sync;
    fn decode(row: Row) -> Result<DueSensor<Self>, ControlError>;
    fn listens(&self) -> bool;
    fn on_resume(&self) -> Option<crate::scheduler::models::SensorResume>;
    fn backlog(
        &self,
        transaction: ControlTransaction,
        scope: EventScope<'_>,
        cursor: &SensorCursor,
    ) -> impl Future<
        Output = Result<(ControlTransaction, crate::sensors::models::PausedBacklog), ControlError>,
    > + Send;
    fn skip_unordered(
        &self,
        transaction: ControlTransaction,
        scope: EventScope<'_>,
    ) -> impl Future<Output = Result<ControlTransaction, ControlError>> + Send;
    fn interval(&self) -> chrono::TimeDelta;
    fn fingerprint(&self) -> Result<String, ControlError>;
    fn subject(event: &Self::Event) -> &str;
    fn trigger_change(id: Uuid) -> ChangeKey;
    fn next(
        &self,
        transaction: ControlTransaction,
        scope: EventScope<'_>,
        cursor: &SensorCursor,
    ) -> impl Future<Output = SensorPage<Self::Event>> + Send;
    fn dispatch(
        transaction: ControlTransaction,
        request: &Evaluation<Self>,
        rechecked: bool,
    ) -> impl Future<Output = Result<ControlTransaction, ControlError>> + Send;
    fn result(
        transaction: ControlTransaction,
        request: &Evaluation<Self>,
    ) -> impl Future<
        Output = Result<(ControlTransaction, Option<SensorEvaluationOutcome>), ControlError>,
    > + Send;
    fn delivered(
        transaction: ControlTransaction,
        request: &Evaluation<Self>,
    ) -> impl Future<Output = Result<ControlTransaction, ControlError>> + Send;
}
