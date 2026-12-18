//! Reuse one credential-bearing pool for the location's outbound work channel.

use crate::releases::main::client_release::client_release;
use uuid::Uuid;

use crate::platform::models::LocationWorkClient;
use dagnet_api::api::errors::ClientError;
use dagnet_api::api::main::connect_client::connect_client;

pub fn connect_location_work(
    (server_url, bearer): (&str, &str),
    location_id: Uuid,
) -> Result<LocationWorkClient, ClientError> {
    let connection = connect_client(server_url, bearer, client_release())?;
    let work_url =
        connection.endpoint(&["api", "locations", &location_id.to_string(), "work", ""])?;
    Ok(LocationWorkClient {
        connection,
        work_url,
        location_id,
    })
}
