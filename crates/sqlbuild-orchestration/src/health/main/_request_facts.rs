//! What one timed API request asked, answered and spent its time on, as the server log and Recall keep it.

use std::sync::PoisonError;
use std::sync::atomic::Ordering;
use std::time::Duration;

use chrono::SecondsFormat;
use sqlbuild_recall::records::models::ServerRequestFacts;
use uuid::Uuid;

use crate::health::models::RequestRecording;
use dagnet_server::health::models::TimedRequest;

/// The facts of `timed`, which took `took`. The route is its template, or the path when no route matched, and the path carries no query string, so no secret or SQL is kept. A request without an ID gets one.
pub(crate) fn request_facts(
    timed: &TimedRequest<RequestRecording>,
    took: Duration,
) -> ServerRequestFacts {
    let (method, path, request_id) = &timed.asked;
    let timings = &timed.timings;
    let route: String = timings
        .store
        .route
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .unwrap_or_else(|| path.clone());
    let person_id: Option<String> = timings
        .person_id
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .map(|id| id.to_string());
    let snapshot_id: Option<String> = timings
        .snapshot
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .map(|id| id.to_string());
    let millis = |micros: u64| micros as f64 / 1000.0;
    ServerRequestFacts {
        request_id: request_id.unwrap_or_else(Uuid::now_v7).to_string(),
        requested_at: timed
            .requested_at
            .to_rfc3339_opts(SecondsFormat::Micros, true),
        server_id: timed.recording.server_id.to_string(),
        method: method.clone(),
        route,
        path: path.clone(),
        status: timed.answered.map(|(status, _)| status),
        duration_ms: took.as_nanos() as f64 / 1_000_000.0,
        response_bytes: timed.answered.and_then(|(_, bytes)| bytes),
        person_id,
        decode_wait_ms: millis(timings.decode_wait_micros.load(Ordering::Relaxed)),
        decoded_nodes: timings.decoded.0.load(Ordering::Relaxed),
        decoded_mib: timings.decoded.1.load(Ordering::Relaxed) as f64 / (1024.0 * 1024.0),
        store_statements: timings.store.statements.0.load(Ordering::Relaxed),
        store_ms: millis(timings.store.statements.1.load(Ordering::Relaxed)),
        snapshot_id,
        target: None,
    }
}
