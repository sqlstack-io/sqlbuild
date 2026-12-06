//! Share bounded JSON transport without exposing server bodies or credential-bearing URLs.

use serde::de::DeserializeOwned;

use crate::api::errors::ClientError;
use crate::api::main::client_response_headers::client_response_headers;

pub(crate) async fn client_response<T: DeserializeOwned>(
    request: reqwest::RequestBuilder,
) -> Result<T, ClientError> {
    Ok(client_response_headers(request).await?.1)
}
