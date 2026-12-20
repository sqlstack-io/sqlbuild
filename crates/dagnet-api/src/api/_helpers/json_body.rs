//! Decoding and refusing JSON request bodies: content type and encoding checks, bounded reads, and axum's refusal statuses.

use std::io::Read;

use axum::body::Bytes;
use axum::extract::{FromRequest, Request};
use axum::http::{HeaderMap, StatusCode, header};
use serde::de::DeserializeOwned;

use crate::api::constants::{IDENTITY_ENCODING, JSON_MEDIA_TYPE};
use crate::api::errors::ApiError;
use crate::api::models::{ApiErrorCode, BoundedReader, JsonBody};

/// A plain JSON body, refused as `request_json` refuses one; the body size limit is the route's.
impl<T: DeserializeOwned, S: Send + Sync> FromRequest<S> for JsonBody<T> {
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        if !json_content(request.headers()) {
            return Err(unsupported_json());
        }
        let body = Bytes::from_request(request, state)
            .await
            .map_err(|refusal| {
                let status = refusal.status();
                rejection(status, refusal.body_text())
            })?;
        parse_json(&body).map(Self)
    }
}

impl<R: Read> Read for BoundedReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let window = buffer.len().min(self.remaining.saturating_add(1));
        let read = self.inner.read(&mut buffer[..window])?;
        if read > self.remaining {
            self.exceeded = true;
            return Err(std::io::Error::other("decompressed body exceeds its bound"));
        }
        self.remaining -= read;
        Ok(read)
    }
}

pub(crate) fn json_content(headers: &HeaderMap) -> bool {
    let Some(value) = headers.get(header::CONTENT_TYPE) else {
        return false;
    };
    let Ok(text) = value.to_str() else {
        return false;
    };
    let essence: String = text
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    essence == JSON_MEDIA_TYPE
        || (essence.starts_with("application/") && essence.ends_with("+json"))
}

/// Declared encodings other than identity, in order; an unreadable header is refused.
pub(crate) fn encodings(headers: &HeaderMap) -> Result<Vec<String>, ApiError> {
    let mut encodings: Vec<String> = Vec::new();
    for value in headers.get_all(header::CONTENT_ENCODING) {
        let text = value.to_str().map_err(|_| {
            rejection(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "only gzip content encoding is accepted".into(),
            )
        })?;
        encodings.extend(
            text.split(',')
                .map(|encoding| encoding.trim().to_ascii_lowercase())
                .filter(|encoding| !encoding.is_empty() && encoding != IDENTITY_ENCODING),
        );
    }
    Ok(encodings)
}

/// `body` as one JSON value with nothing after it, refused with the field it failed at.
pub(crate) fn parse_json<T: DeserializeOwned>(body: &[u8]) -> Result<T, ApiError> {
    let mut deserializer: serde_json::Deserializer<serde_json::de::SliceRead<'_>> =
        serde_json::Deserializer::from_slice(body);
    let value: T = serde_path_to_error::deserialize(&mut deserializer)
        .map_err(|error| parse_rejection(&error))?;
    deserializer
        .end()
        .map_err(|error| trailing_rejection(&error))?;
    Ok(value)
}

/// A body with more than one JSON value, which axum's extractor also refuses as malformed.
pub(crate) fn trailing_rejection(error: &serde_json::Error) -> ApiError {
    ApiError {
        code: Some(ApiErrorCode::MalformedBody),
        ..rejection(
            StatusCode::BAD_REQUEST,
            format!("Failed to parse the request body as JSON: {error}"),
        )
    }
}

/// The statuses axum's JSON extractor uses: malformed JSON is 400, a wrong shape is 422 naming the field.
pub(crate) fn parse_rejection(error: &serde_path_to_error::Error<serde_json::Error>) -> ApiError {
    let path: String = error.path().to_string();
    if error.inner().is_data() {
        ApiError {
            code: Some(ApiErrorCode::WrongShape),
            field: error
                .path()
                .iter()
                .next()
                .is_some()
                .then(|| path.as_str().into()),
            ..rejection(
                StatusCode::UNPROCESSABLE_ENTITY,
                format!(
                    "Failed to deserialize the JSON body into the target type: {path}: {}",
                    error.inner()
                ),
            )
        }
    } else {
        ApiError {
            code: Some(ApiErrorCode::MalformedBody),
            ..rejection(
                StatusCode::BAD_REQUEST,
                format!(
                    "Failed to parse the request body as JSON: {}",
                    error.inner()
                ),
            )
        }
    }
}

/// A gzip body whose stream or trailer doesn't decode.
pub(crate) fn invalid_gzip() -> ApiError {
    ApiError {
        code: Some(ApiErrorCode::MalformedBody),
        ..rejection(
            StatusCode::BAD_REQUEST,
            "request body is not valid gzip".into(),
        )
    }
}

pub(crate) fn unsupported_json() -> ApiError {
    rejection(
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "expected an application/json body".into(),
    )
}

pub(crate) fn rejection(status: StatusCode, message: String) -> ApiError {
    ApiError {
        status,
        message,
        decision_id: None,
        code: None,
        field: None,
        cause: None,
    }
}
