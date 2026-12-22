//! Deliver an admin result: a secret, rows or JSON on stdout, then the line saying what was done on stderr.

use crate::admin::_helpers::results::result_json;
use crate::admin::_helpers::rows::stdout_text;
use crate::admin::_helpers::summaries::summary_line;
use crate::terminal::main::write_output::write_output;

use crate::admin::constants::ADMIN_DELIVERY_FAILED;
use crate::admin::models::AdminDone;
use crate::argv::models::Stream;

/// Print `done` and return the exit status; the line follows only output that arrived.
pub fn deliver_admin_result<R: serde::Serialize>(
    done: &AdminDone<R>,
    json: bool,
    work_rows: impl FnOnce(&R, chrono::DateTime<chrono::Utc>) -> Vec<Vec<String>>,
) -> i32 {
    let (stdout, summary): (String, Option<String>) = if json {
        (format!("{}\n", result_json(done)), None)
    } else {
        (stdout_text(done, work_rows), summary_line(done))
    };
    if write_output(&[(Stream::Stdout, &stdout)]).is_some() {
        drop(write_output(&[(Stream::Stderr, ADMIN_DELIVERY_FAILED)]));
        return 1;
    }
    if let Some(summary) = summary {
        drop(write_output(&[(Stream::Stderr, &format!("{summary}\n"))]));
    }
    0
}
