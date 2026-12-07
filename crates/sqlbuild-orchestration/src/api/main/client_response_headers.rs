//! A bounded JSON response with the headers it came with, without exposing credential-bearing URLs.

use reqwest::header::HeaderMap;
use serde::de::DeserializeOwned;

use crate::api::errors::ClientError;
use crate::api::main::client_refusal::client_refusal;

pub(crate) async fn client_response_headers<T: DeserializeOwned>(
    request: reqwest::RequestBuilder,
) -> Result<(HeaderMap, T), ClientError> {
    let response = request.send().await.map_err(reqwest::Error::without_url)?;
    if !response.status().is_success() {
        return Err(client_refusal(response).await);
    }
    let headers = response.headers().clone();
    Ok((
        headers,
        response.json().await.map_err(reqwest::Error::without_url)?,
    ))
}
