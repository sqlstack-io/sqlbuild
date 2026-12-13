//! Write a slow API request to the server log, with where its time went.

use sqlbuild_recall::records::models::ServerRequestFacts;

/// One `key=value` log line for `request`: what it asked, its status and size (`-` when its client went away first), who asked, and its time in the decode budget queue, in snapshot decodes and in control store statements. Times are whole milliseconds.
pub(crate) fn log_slow_request(request: &ServerRequestFacts) {
    let dash = |value: Option<String>| value.unwrap_or_else(|| "-".to_owned());
    let whole = |millis: f64| millis as u64;
    eprintln!(
        "slow_request method={} route={} path={} status={} duration_ms={} bytes={} person={} \
         request={} decode_wait_ms={} decoded_nodes={} decoded_mib={:.1} store_statements={} \
         store_ms={}",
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
    );
}
