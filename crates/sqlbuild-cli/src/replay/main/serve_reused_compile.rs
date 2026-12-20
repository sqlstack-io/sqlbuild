//! Replay the stored compile when the launch record still matches, as the Python CLI would.

use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use crate::replay::_helpers::records::{read_record, reuse_rules};
use crate::replay::_helpers::serving::{served, stored_output};
use dagnet_cli::replay::main::output_file_identities::output_file_identities;
use dagnet_cli::replay::main::replay_output::replay_output;
use dagnet_core::compute_logs::models::CaptureStart;

/// The exit code of a natively served reuse hit, or `None` to hand the invocation to Python.
pub fn serve_reused_compile(
    record_path: &Path,
    key: &str,
    started: (Instant, SystemTime),
) -> Option<i64> {
    let record = read_record(record_path, key)?;
    let rules = reuse_rules(&record.rules, output_file_identities());
    let output = stored_output(&record, &rules)?;
    let invocation = served(&record, &output, started.0)?;
    let capture = record.capture.as_ref().map(|capture| CaptureStart {
        root: PathBuf::from(&capture.root),
        command: capture.command.clone(),
        project_dir: capture.project_dir.clone(),
        target: capture.target.clone(),
        started_at: started.1,
    });
    Some(replay_output(invocation, capture, "Compile"))
}
