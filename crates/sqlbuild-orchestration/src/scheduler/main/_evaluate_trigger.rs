use crate::scheduler::models::ProjectScheduler;
use dagnet_control::scheduler::models::{SchedulerLease, TickPlan};
use dagnet_server::scheduler::types::SchedulerHost;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;
pub(crate) async fn evaluate_trigger(
    store: &ControlStore,
    lease: &SchedulerLease,
    trigger_id: Uuid,
) -> Result<Option<TickPlan>, ControlError> {
    ProjectScheduler::evaluate_schedule(store, lease, trigger_id).await
}
