//! An HTTP client that sends a service account's key with every request, for commands that read person routes as that account.

use crate::api::errors::ClientError;
use crate::api::main::connect_client::connect_client;
use crate::api::models::ClientRelease;

/// A client for `server_url` carrying `key`, after the same origin checks and plain-HTTP warning as every key client.
pub fn connect_key_client(
    server_url: &str,
    key: &str,
    release: ClientRelease,
) -> Result<reqwest::Client, ClientError> {
    connect_client(server_url, key, release).map(|connection| connection.client)
}
