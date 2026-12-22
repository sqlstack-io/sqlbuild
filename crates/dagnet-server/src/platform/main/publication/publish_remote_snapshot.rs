//! A code location sends retained compiled data over HTTP and never opens the control store.

use dagnet_api::api::models::ClientRelease;
use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::{CONTENT_ENCODING, CONTENT_TYPE};

use crate::platform::constants::PUBLISH_TIMEOUT_SECONDS;
use crate::platform::models::SnapshotRecord;

use dagnet_api::api::constants::{BODY_BYTES, GZIP_ENCODING, JSON_MEDIA_TYPE};
use dagnet_api::api::errors::ClientError;
use dagnet_api::api::main::client_response::client_response;
use dagnet_api::api::main::connect_client::connect_client;
use dagnet_store::store::main::compress::compress;

/// Sends the snapshot gzip-encoded, and once more as plain JSON when a server refuses the encoding and the plain body fits the wire bound.
pub async fn publish_remote_snapshot(
    (server_url, bearer, release): (&str, &str, ClientRelease),
    (location_id, target): (uuid::Uuid, &str),
    input: &impl serde::Serialize,
) -> Result<SnapshotRecord, ClientError> {
    let connection = connect_client(server_url, bearer, release)?;
    let url = connection.endpoint(&[
        "api",
        "locations",
        &location_id.to_string(),
        "targets",
        target,
        "snapshots",
    ])?;
    let body = serde_json::to_vec(input)
        .map_err(|_| ClientError::Configuration("snapshot is not serializable as JSON"))?;
    let gzipped =
        compress(&body).map_err(|_| ClientError::Configuration("snapshot could not be gzipped"))?;
    let request = |body: Vec<u8>| {
        connection
            .client
            .post(url.clone())
            .timeout(Duration::from_secs(PUBLISH_TIMEOUT_SECONDS))
            .header(CONTENT_TYPE, JSON_MEDIA_TYPE)
            .body(body)
    };
    match client_response(request(gzipped).header(CONTENT_ENCODING, GZIP_ENCODING)).await {
        Err(error)
            if error.status().is_some_and(|status| {
                status == StatusCode::BAD_REQUEST || status == StatusCode::UNSUPPORTED_MEDIA_TYPE
            }) && body.len() <= BODY_BYTES =>
        {
            client_response(request(body)).await
        }
        result => result,
    }
}
