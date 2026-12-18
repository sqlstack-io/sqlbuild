//! Write a slow API request to the server log, with where its time went.

use std::sync::atomic::Ordering;

use sqlbuild_recall::records::models::ServerRequestFacts;

use crate::health::models::RequestTimings;

/// One `key=value` log line for `request`: what it asked, its status and size (`-` when its client went away first), who asked, and its time in the decode budget queue, in snapshot decodes, in control store statements and, from `timings`, waiting for control store writer turns: how many it took, how long it waited for them in all and its longest single wait, so queueing for the writer reads apart from slow statements. Times are whole milliseconds.
pub(crate) fn log_slow_request(request: &ServerRequestFacts, timings: &RequestTimings) {
    let dash = |value: Option<String>| value.unwrap_or_else(|| "-".to_owned());
    let whole = |millis: f64| millis as u64;
    let (turns, waited, longest) = &timings.store.writer;
    let millis = |micros: &std::sync::atomic::AtomicU64| micros.load(Ordering::Relaxed) / 1000;
    let line: String = format!(
        "slow_request method={} route={} path={} status={} duration_ms={} bytes={} person={} \
         request={} decode_wait_ms={} decoded_nodes={} decoded_mib={:.1} store_statements={} \
         store_ms={} writer_turns={} writer_wait_ms={} longest_writer_wait_ms={}",
        request.method,
        request.route,
        request.path,
        dash(request.status.map(|status| status.to_string())),
        whole(request.duration_ms),
        dash(request.response_bytes.map(|bytes| bytes.to_string())),
        dash(request.person_id.clone()),
        request.request_id,
        whole(request.decode_wait_ms),
        request.decoded_nodes,
        request.decoded_mib,
        request.store_statements,
        whole(request.store_ms),
        turns.load(Ordering::Relaxed),
        millis(waited),
        millis(longest),
    );
    eprintln!("{line}");
    #[cfg(test)]
    crate::health::tests::helpers::note_server_log(&line);
}
