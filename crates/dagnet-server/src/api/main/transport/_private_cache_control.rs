use crate::api::constants::{
    EVENT_STREAM_MEDIA_TYPE, STREAM_BUFFERING_HEADER, STREAM_CACHE_CONTROL,
};
use axum::{
    http::{HeaderValue, header},
    response::Response,
};
/// Never store authenticated responses; let no proxy cache, compress or buffer an event stream.
pub(in crate::api) fn private_cache_control(response: &mut Response) {
    let streamed = response
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|value| {
            value
                .as_bytes()
                .starts_with(EVENT_STREAM_MEDIA_TYPE.as_bytes())
        });
    let headers = response.headers_mut();
    if streamed {
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static(STREAM_CACHE_CONTROL),
        );
        headers.insert(STREAM_BUFFERING_HEADER, HeaderValue::from_static("no"));
    } else {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
}
