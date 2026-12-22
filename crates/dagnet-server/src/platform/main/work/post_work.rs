//! Send a progress report or a final result under the same authenticated work endpoint.
use dagnet_api::api::errors::ClientError;
use dagnet_api::api::main::client_response::client_response;
use dagnet_api::api::models::MutationResponse;

pub async fn post_work(
    client: &reqwest::Client,
    endpoint: &reqwest::Url,
    path: &str,
    body: &impl serde::Serialize,
) -> Result<bool, ClientError> {
    let response: MutationResponse =
        client_response(client.post(format!("{endpoint}{path}")).json(body)).await?;
    Ok(response.applied)
}
