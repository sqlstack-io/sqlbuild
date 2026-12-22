//! Bound worker requests have deadlines and must never follow credential-bearing redirects.

use dagnet_api::api::models::ClientRelease;
use uuid::Uuid;

use crate::worker::models::WorkerConnection;
use dagnet_api::api::errors::ClientError;
use dagnet_api::api::main::connect_client::connect_client;

/// Connect to an API origin or path prefix using the launcher's run-scoped bearer.
pub fn connect_worker(
    release: ClientRelease,
    server_url: &str,
    bearer: &str,
    (run_id, claim_id): (Uuid, Uuid),
) -> Result<WorkerConnection, ClientError> {
    let connection = connect_client(server_url, bearer, release)?;
    let run_url = connection.endpoint(&["api", "runs", &run_id.to_string(), ""])?;
    Ok(WorkerConnection {
        connection,
        run_url,
        run_id,
        claim_id,
    })
}
