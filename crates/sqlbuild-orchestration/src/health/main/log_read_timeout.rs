//! Write a read the control database stopped at its statement limit to the server log, by the request and what it read.

/// One log line for a read the control database stopped at its statement limit, naming the request and what it read.
pub(crate) fn log_read_timeout(request_id: uuid::Uuid, read: &str) {
    eprintln!(
        "A read ran past the control database's statement limit and was stopped (request {request_id}): {read}"
    );
}
