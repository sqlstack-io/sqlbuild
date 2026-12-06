//! A bounded JSON response with the headers it came with, without exposing credential-bearing URLs.

use reqwest::header::HeaderMap;
use serde::de::DeserializeOwned;

use crate::api::errors::ClientError;

pub(crate) async fn client_response_headers<T: DeserializeOwned>(
    request: reqwest::RequestBuilder,
) -> Result<(HeaderMap, T), ClientError> {
    let response = request.send().await.map_err(reqwest::Error::without_url)?;
    if !response.status().is_success() {
        return Err(ClientError::Rejected(response.status()));
    }
    let headers = response.headers().clone();
    Ok((
        headers,
        response.json().await.map_err(reqwest::Error::without_url)?,
    ))
}
