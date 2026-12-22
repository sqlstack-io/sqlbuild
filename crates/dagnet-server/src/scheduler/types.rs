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
