//! A dedicated native runtime reports progress on claimed work, so a busy compile or a blocked location loop can't make healthy work look stalled.

use uuid::Uuid;

use crate::platform::models::LocationWorkClient;
use dagnet_api::api::errors::ClientError;
use dagnet_server::platform::models::WorkProgressPings;

/// Report `step` on the claimed `request_id` now and every interval, until the returned pings drop or the server refuses them.
pub fn start_work_progress(
    client: &LocationWorkClient,
    (request_id, claim_id, session_id): (Uuid, Uuid, Uuid),
    step: &str,
) -> Result<WorkProgressPings, ClientError> {
    let stop_marker = std::env::temp_dir().join(format!("sqb-work-stop-{request_id}"));
    dagnet_server::platform::main::work::start_work_progress::start_work_progress(
        (&client.connection, &client.work_url),
        (request_id, claim_id, session_id),
        step,
        (stop_marker, "sqb-work-progress".into()),
    )
}
