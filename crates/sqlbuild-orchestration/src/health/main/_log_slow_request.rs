//! Write a slow API request to the server log, with where its time went.

use std::sync::PoisonError;
use std::sync::atomic::Ordering;
use std::time::Duration;

use uuid::Uuid;

use crate::health::models::RequestTimings;

/// One `key=value` log line for a request that took `took`: what it asked, its status and size (`-` when its client went away first), who asked, and its time in the decode budget queue, in snapshot decodes, waiting for this process's writer turns, and in control store statements. The path carries no query string, so no secret or SQL reaches the log.
pub(crate) fn log_slow_request(
    (method, path, request_id): (&str, &str, Option<Uuid>),
    (answered, took): (Option<(u16, Option<u64>)>, Duration),
    timings: &RequestTimings,
) {
    let route: String = timings
        .route
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .unwrap_or_else(|| path.to_owned());
    let person: String = timings
        .person_id
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .map_or_else(|| "-".to_owned(), |id| id.to_string());
    let (status, bytes) = answered.map_or_else(
        || ("-".to_owned(), "-".to_owned()),
        |(status, bytes)| {
            (
                status.to_string(),
                bytes.map_or_else(|| "-".to_owned(), |bytes| bytes.to_string()),
            )
        },
    );
    let millis = |micros: u64| micros / 1000;
    eprintln!(
        "slow_request method={method} route={route} path={path} status={status} duration_ms={} \
         bytes={bytes} person={person} request={} decode_wait_ms={} decoded_nodes={} \
         decoded_mib={:.1} writer_turns={} writer_wait_ms={} writer_longest_wait_ms={} \
         store_statements={} store_ms={}",
        took.as_millis(),
        request_id.map_or_else(|| "-".to_owned(), |id| id.to_string()),
        millis(timings.decode_wait_micros.load(Ordering::Relaxed)),
        timings.decoded.0.load(Ordering::Relaxed),
        timings.decoded.1.load(Ordering::Relaxed) as f64 / (1024.0 * 1024.0),
        timings.writer.0.load(Ordering::Relaxed),
        millis(timings.writer.1.load(Ordering::Relaxed)),
        millis(timings.writer.2.load(Ordering::Relaxed)),
        timings.store.0.load(Ordering::Relaxed),
        millis(timings.store.1.load(Ordering::Relaxed)),
    );
}
