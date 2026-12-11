//! `server_request_row`: one API request a server recorded.

use crate::records::_helpers::rows::{finish_row, integer, optional_text, text};
use crate::records::models::{RecallRow, RecallValue, RowEnvelope, ServerRequestFacts};
use crate::schema::models::Table;

/// A `recall_server_requests` row under the server's `envelope`.
#[must_use]
pub fn server_request_row(envelope: &RowEnvelope, request: &ServerRequestFacts) -> RecallRow {
    finish_row(
        Table::ServerRequests,
        envelope,
        vec![
            ("request_id", text(&request.request_id)),
            ("requested_at", text(&request.requested_at)),
            ("server_id", text(&request.server_id)),
            ("method", text(&request.method)),
            ("route", text(&request.route)),
            ("path", text(&request.path)),
            (
                "status",
                request
                    .status
                    .map_or(RecallValue::Null, |status| integer(u64::from(status))),
            ),
            ("duration_ms", RecallValue::Real(request.duration_ms)),
            (
                "response_bytes",
                request.response_bytes.map_or(RecallValue::Null, integer),
            ),
            ("person_id", optional_text(request.person_id.as_deref())),
            ("decode_wait_ms", RecallValue::Real(request.decode_wait_ms)),
            ("decoded_nodes", integer(request.decoded_nodes)),
            ("decoded_mib", RecallValue::Real(request.decoded_mib)),
            ("store_statements", integer(request.store_statements)),
            ("store_ms", RecallValue::Real(request.store_ms)),
            ("snapshot_id", optional_text(request.snapshot_id.as_deref())),
            ("target", optional_text(request.target.as_deref())),
        ],
    )
}
