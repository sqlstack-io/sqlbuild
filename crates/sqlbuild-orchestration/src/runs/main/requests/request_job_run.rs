//! Direct-store owners queue published jobs without supplying or widening their write scope.

use crate::runs::_helpers::requests::manual_job::request_job_run_in;
use crate::runs::models::JobRunRequest;
use crate::runs::types::CommandPlanner;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::ControlStore;

/// The context is a trusted control-store owner, not a role supplied by an HTTP caller; without a planner the job cannot be narrowed.
pub async fn request_job_run(
    store: &ControlStore,
    (context, planner): (&AuditContext, Option<&dyn CommandPlanner>),
    request: &JobRunRequest,
) -> Result<bool, ControlError> {
    write(store, |transaction| {
        request_job_run_in(transaction, (context, None), (planner, request))
    })
    .await
}
