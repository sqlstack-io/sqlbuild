//! Browser callers cannot take the trusted local-owner path or supply an execution write set.

use uuid::Uuid;

use crate::run_core::runs::main::requests::cancel_person_run::cancel_person_run;
use crate::runs::_helpers::requests::adhoc::request_adhoc_run_in;
use crate::runs::_helpers::requests::manual_job::request_job_run_in;
use crate::runs::models::PersonRunRequest;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::ControlStore;

/// A person queues a published job or an ad-hoc command, or cancels a run; each is authorised on the nodes it covers.
pub async fn request_person_run(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    request: PersonRunRequest<'_>,
) -> Result<bool, ControlError> {
    match request {
        PersonRunRequest::Cancel(request) => {
            cancel_person_run::<crate::runs::models::SqlRunHost>(
                store,
                (context, credentials),
                request,
            )
            .await
        }
        PersonRunRequest::Job(planner, request) => {
            write(store, |transaction| async move {
                request_job_run_in(
                    transaction,
                    (context, Some(credentials)),
                    (Some(planner), request),
                )
                .await
            })
            .await
        }
        PersonRunRequest::Adhoc(planner, request) => {
            write(store, |transaction| async move {
                request_adhoc_run_in(transaction, (context, credentials), (planner, request)).await
            })
            .await
        }
    }
}
