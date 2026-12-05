//! A keyed caller asks for a republish or reads one back over the bearer transport, HTTP or HTTPS.

use uuid::Uuid;

use crate::api::errors::ClientError;
use crate::api::main::connect_client::connect_client;
use crate::api::models::ApiErrorBody;
use crate::platform::models::{RepublishCall, RepublishStatus};

/// The republish as `key`'s principal sees it after `call`; `None` when there is no such request. A refused request carries the server's reason, such as an `--expect` naming a set the target doesn't discover.
pub async fn call_remote_republish(
    (server_url, key): (&str, &str),
    (location_id, target): (Uuid, &str),
    call: RepublishCall<'_>,
) -> Result<Option<RepublishStatus>, ClientError> {
    let connection = connect_client(server_url, key)?;
    let location: String = location_id.to_string();
    let base = [
        "api",
        "control",
        "locations",
        &location,
        "targets",
        target,
        "republish",
    ];
    let request = match call {
        RepublishCall::Request(request) => connection
            .client
            .post(connection.endpoint(&base)?)
            .json(request),
        RepublishCall::Read { request_id, wait } => {
            let request_id: String = request_id.to_string();
            let url = connection.endpoint(&[&base[..], &[request_id.as_str()]].concat())?;
            connection.client.get(url).query(&[("wait", wait)])
        }
    };
    let response = request.send().await.map_err(reqwest::Error::without_url)?;
    let status = response.status();
    if status.is_client_error() {
        return Err(match response.json::<ApiErrorBody>().await {
            Ok(body) => ClientError::Refused(status, body.error),
            Err(_) => ClientError::Rejected(status),
        });
    }
    if !status.is_success() {
        return Err(ClientError::Rejected(status));
    }
    Ok(response.json().await.map_err(reqwest::Error::without_url)?)
}
