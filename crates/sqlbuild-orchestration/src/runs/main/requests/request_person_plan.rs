//! A person plans a build command on the location; the plan never becomes a run.

use uuid::Uuid;

use crate::runs::_helpers::requests::plan::request_plan_in;
use crate::runs::models::{PlanAccepted, PlanRequest};
use crate::runs::types::CommandPlanner;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::ControlStore;

/// Queue `request` on `(location_id, target)`, or follow the person's unfinished plan of the same command; names the plan to read.
pub async fn request_person_plan(
    store: &ControlStore,
    (context, credentials, planner): (&AuditContext, Uuid, &dyn CommandPlanner),
    (location_id, target, request): (Uuid, &str, &PlanRequest),
) -> Result<PlanAccepted, ControlError> {
    write(store, |transaction| async move {
        request_plan_in(
            transaction,
            (context, credentials, planner),
            (location_id, target, request),
        )
        .await
    })
    .await
}
