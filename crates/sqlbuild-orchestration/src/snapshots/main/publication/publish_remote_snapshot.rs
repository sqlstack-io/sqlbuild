//! Publish SQLBuild's snapshot with its machine release header.
use crate::releases::main::client_release::client_release;
use crate::snapshots::models::SnapshotInput;
use dagnet_api::api::errors::ClientError;
use dagnet_server::platform::models::SnapshotRecord;
pub async fn publish_remote_snapshot(
    server_url: &str,
    bearer: &str,
    input: &SnapshotInput,
) -> Result<SnapshotRecord, ClientError> {
    dagnet_server::platform::main::publication::publish_remote_snapshot::publish_remote_snapshot(
        (server_url, bearer, client_release()),
        (input.location_id, &input.target),
        input,
    )
    .await
}
