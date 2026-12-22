//! A trigger's scope, sensor cursor and projection depend on the host's job definitions.
use crate::scheduler::models::{SensorChoiceNeeded, TriggerChangeRequest};
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
use uuid::Uuid;

pub trait TriggerOperator {
    fn authorize(
        transaction: ControlTransaction,
        who: (&AuditContext, Uuid),
        request: &TriggerChangeRequest,
    ) -> impl Future<
        Output = Result<(ControlTransaction, (AuditContext, TriggerChangeRequest)), ControlError>,
    > + Send;
    fn choice_needed(
        transaction: ControlTransaction,
        request: &TriggerChangeRequest,
    ) -> impl Future<Output = Result<(ControlTransaction, Option<SensorChoiceNeeded>), ControlError>>
    + Send;
    fn apply(
        transaction: ControlTransaction,
        context: &AuditContext,
        request: &TriggerChangeRequest,
    ) -> impl Future<Output = Result<(ControlTransaction, bool), ControlError>> + Send;
}

/// The event and its trigger, while the same snapshot is still live.
pub type OpenTrigger<State, Failure> = (
    crate::events::models::PlatformEventEnvelope<
        crate::events::models::PlatformEvent<State, Failure>,
    >,
    crate::scheduler::models::PublishedTrigger,
);

use crate::scheduler::models::SchedulerCycle;
use dagnet_control::scheduler::models::SchedulerLease;

use dagnet_store::store::models::ControlStore;

/// Physical process ownership survives leadership loss, but durable writes require a live fence.
pub trait RunLauncher {
    /// Report a new unit of work within a poll that may inspect many workers.
    fn entering(&self, step: &'static str, lease: Option<&SchedulerLease>) {
        dagnet_control::scheduler::main::entering::entering(step, lease);
    }

    fn poll(
        &mut self,
        store: &ControlStore,
        lease: Option<&SchedulerLease>,
    ) -> impl Future<Output = Result<(), ControlError>> + Send;

    fn shutdown(
        &mut self,
        store: &ControlStore,
        lease: Option<&SchedulerLease>,
    ) -> impl Future<Output = Result<(), ControlError>> + Send;

    /// Hears each completed cycle, with its phase timings, before the launcher polls.
    fn cycled(&mut self, _cycle: &SchedulerCycle) {}

    /// Hears each transient store failure or lost lease the scheduler retries instead of stopping.
    fn retrying(&mut self, _error: &ControlError) {}
}

/// Resolve published jobs, evaluate project sensors and monitor the host's run lifecycle.
pub trait SchedulerHost: Send + Sync + Sized + 'static {
    fn evaluate_schedule(
        store: &ControlStore,
        lease: &SchedulerLease,
        trigger_id: Uuid,
    ) -> impl Future<
        Output = Result<Option<dagnet_control::scheduler::models::TickPlan>, ControlError>,
    > + Send {
        crate::scheduler::main::_evaluate_trigger::evaluate_trigger::<Self>(
            store, lease, trigger_id,
        )
    }
    const MONITOR_BATCH_SIZE: usize;
    fn log(line: &str);
    fn trigger_change(id: Uuid) -> dagnet_store::store::models::ChangeKey;
    fn monitor(
        store: &ControlStore,
        lease: &SchedulerLease,
    ) -> impl Future<Output = Result<usize, ControlError>> + Send;
    type Definition: Send + Sync;
    type Job: Send + Sync;
    type Kind: Send + Sync;
    type Inputs: Send + Sync;
    fn decode(
        row: dagnet_store::store::types::Row,
    ) -> Result<PublishedSchedule<Self>, ControlError>;
    fn schedule(trigger: &PublishedSchedule<Self>) -> &dagnet_control::scheduler::models::Schedule;
    fn queues(trigger: &PublishedSchedule<Self>) -> bool;
    fn covers(request: &serde_json::Value) -> bool;
    fn freeze(
        transaction: ControlTransaction,
        trigger: &PublishedSchedule<Self>,
    ) -> impl Future<Output = Result<(ControlTransaction, Self::Inputs), ControlError>> + Send;
    fn queue(
        transaction: ControlTransaction,
        job: (&PublishedSchedule<Self>, &Self::Inputs),
        ids: (Uuid, Uuid),
    ) -> impl Future<Output = Result<ControlTransaction, ControlError>> + Send;
    fn sensor(
        store: &ControlStore,
        lease: &SchedulerLease,
        trigger: (Uuid, Option<&str>),
    ) -> impl Future<Output = Result<Option<usize>, ControlError>> + Send;
    fn skip(
        store: &ControlStore,
        lease: &SchedulerLease,
        id: Uuid,
        error: Option<&ControlError>,
    ) -> impl Future<Output = Result<(), ControlError>> + Send;
}

pub type PublishedSchedule<H> = crate::scheduler::models::DueTrigger<
    <H as SchedulerHost>::Definition,
    <H as SchedulerHost>::Job,
    <H as SchedulerHost>::Kind,
>;
