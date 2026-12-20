//! Emit a validated replay and capture it using the same streams as a live command.

use crate::compute_logs::main::finish_capture::finish_capture;
use crate::compute_logs::main::start_capture::start_capture;
use crate::compute_logs::models::{CaptureEnd, CaptureStart};
use crate::replay::_helpers::console::write_streams;
use crate::replay::constants::OUTPUT_FAILURE_EXIT_CODE;
use crate::replay::models::ServedInvocation;

/// Capture failures are best effort. A console write failure changes the command's exit code.
pub fn replay_output(
    mut invocation: ServedInvocation,
    capture: Option<CaptureStart>,
    command: &str,
) -> i64 {
    let capture = capture.map(start_capture);
    if let Err(error) = write_streams(&invocation.stderr, &invocation.stdout) {
        let message = format!("{command} replay failed: could not write output: {error}\n");
        let _ = write_streams(&message, "");
        invocation.stderr.push_str(&message);
        invocation.exit_code = OUTPUT_FAILURE_EXIT_CODE;
    }
    if let Some(Ok(capture)) = capture {
        let _ = finish_capture(
            capture,
            &CaptureEnd {
                stdout: invocation.stdout.into_bytes(),
                stderr: invocation.stderr.into_bytes(),
                exit_code: invocation.exit_code,
            },
        );
    }
    invocation.exit_code
}
