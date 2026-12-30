//! Bound worker requests have deadlines and must never follow credential-bearing redirects.

use crate::releases::main::client_release::client_release;
use uuid::Uuid;

use crate::worker::errors::WorkerError;
use crate::worker::models::WorkerClient;

/// Connect to an API origin or path prefix using the launcher's run-scoped bearer.
pub fn connect_worker(
    server_url: &str,
    bearer: &str,
    (run_id, claim_id): (Uuid, Uuid),
) -> Result<WorkerClient, WorkerError> {
    Ok(WorkerClient(
        dagnet_server::run_process::main::connect_run_process::connect_run_process(
            client_release(),
            server_url,
            bearer,
            (run_id, claim_id),
        )?,
    ))
}
