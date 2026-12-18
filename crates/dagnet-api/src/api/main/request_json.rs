//! JSON request bodies, some of which may arrive gzip-encoded and are decoded within a decompressed-size bound; a refusal names its code and the field it failed at.

use std::io::BufReader;

use axum::http::{HeaderMap, StatusCode};
use flate2::read::MultiGzDecoder;
use serde::de::DeserializeOwned;

use crate::api::_helpers::json_body::{
    encodings, invalid_gzip, json_content, parse_json, parse_rejection, rejection,
    trailing_rejection, unsupported_json,
};
use crate::api::constants::GZIP_ENCODING;
use crate::api::errors::ApiError;
use crate::api::models::BoundedReader;
use crate::api::types::GzipJsonDeserializer;

/// `body` as JSON after its declared encoding; gzip streams into the parser and stops past `limit` bytes.
pub fn request_json<T: DeserializeOwned>(
    headers: &HeaderMap,
    body: &[u8],
    limit: usize,
) -> Result<T, ApiError> {
    if !json_content(headers) {
        return Err(unsupported_json());
    }
    match encodings(headers)?.as_slice() {
        [] => parse_json(body),
        [encoding] if encoding == GZIP_ENCODING => {
            let mut reader = BoundedReader {
                inner: MultiGzDecoder::new(body),
                remaining: limit,
                exceeded: false,
            };
            let mut deserializer: GzipJsonDeserializer<'_, '_> =
                serde_json::Deserializer::from_reader(BufReader::new(&mut reader));
            let parsed: Result<T, serde_path_to_error::Error<serde_json::Error>> =
                serde_path_to_error::deserialize(&mut deserializer);
            let ended: Result<(), serde_json::Error> = deserializer.end();
            match parsed {
                Ok(_) if reader.exceeded => Err(rejection(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    format!("decompressed body exceeds {limit} bytes"),
                )),
                Ok(value) => match ended {
                    Ok(()) => Ok(value),
                    Err(error) if error.is_io() => Err(invalid_gzip()),
                    Err(error) => Err(trailing_rejection(&error)),
                },
                Err(_) if reader.exceeded => Err(rejection(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    format!("decompressed body exceeds {limit} bytes"),
                )),
                Err(error) if error.inner().is_io() => Err(invalid_gzip()),
                Err(error) => Err(parse_rejection(&error)),
            }
        }
        _ => Err(rejection(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "only gzip content encoding is accepted".into(),
        )),
    }
}
