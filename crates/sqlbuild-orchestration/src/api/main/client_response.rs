//! Share bounded JSON transport without exposing server bodies or credential-bearing URLs.

use serde::de::DeserializeOwned;

use crate::api::errors::ClientError;
use crate::api::main::client_refusal::client_refusal;

pub(crate) async fn client_response<T: DeserializeOwned>(
    request: reqwest::RequestBuilder,
) -> Result<T, ClientError> {
    let response = request.send().await.map_err(reqwest::Error::without_url)?;
    if !response.status().is_success() {
        return Err(client_refusal(response).await);
    }
    Ok(response.json().await.map_err(reqwest::Error::without_url)?)
}
