//! Outbound clients own their pools and name their release; credentials and response bodies stay out of diagnostics.

use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderName, HeaderValue};

use crate::api::constants::{API_CONNECT_TIMEOUT, API_REQUEST_TIMEOUT, VERSION_HEADER};
use crate::api::errors::ClientError;
use crate::api::models::ControlClient;
use crate::releases::main::release_version::release_version;
use crate::tls::main::client_builder::client_builder;

pub(crate) fn http_client(authorization: HeaderValue) -> Result<reqwest::Client, ClientError> {
    let mut headers = HeaderMap::new();
    headers.insert(AUTHORIZATION, authorization);
    if let Some(version) = release_version() {
        headers.insert(
            HeaderName::from_static(VERSION_HEADER),
            HeaderValue::from_static(version),
        );
    }
    Ok(client_builder()
        .default_headers(headers)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(API_REQUEST_TIMEOUT)
        .connect_timeout(API_CONNECT_TIMEOUT)
        .build()?)
}

impl ControlClient {
    pub(crate) fn independent(&self) -> Result<Self, ClientError> {
        Ok(Self {
            client: http_client(self.authorization.clone())?,
            authorization: self.authorization.clone(),
            base_url: self.base_url.clone(),
        })
    }

    pub(crate) fn endpoint(&self, segments: &[&str]) -> Result<reqwest::Url, ClientError> {
        let mut url = self.base_url.clone();
        url.path_segments_mut()
            .map_err(|_| ClientError::Configuration("server URL cannot contain an API path"))?
            .pop_if_empty()
            .extend(segments.iter().copied());
        Ok(url)
    }
}
