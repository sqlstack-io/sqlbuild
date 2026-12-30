//! `output_note`: what a reader of an invocation's output should know about it beyond the bytes.

use dagnet_core::command_output::main::short_invocation_id::short_invocation_id;

use crate::records::constants::SCHEDULER_INVOCATION_PREFIX;
use crate::store::models::OutputTranscript;

/// The note line to show after `transcript`: who recorded a scheduler entry, which has no output, or why a worker's output may be incomplete; none when the output is complete.
#[must_use]
pub fn output_note(transcript: &OutputTranscript) -> Option<String> {
    let invocation_id: &str = &transcript.invocation_id;
    if invocation_id.starts_with(SCHEDULER_INVOCATION_PREFIX) {
        return Some(format!(
            "note: {invocation_id} was recorded by the server's scheduler, not a run process: it holds the scheduler's decisions about the run, such as nodes held back or waiting, and no output\n"
        ));
    }
    let mut problems: Vec<String> = Vec::new();
    if transcript.missing_sequences > 0 {
        problems.push(format!(
            "{} chunk(s) missing ({})",
            transcript.missing_sequences,
            transcript.gap_reason.as_deref().unwrap_or("unexplained")
        ));
    }
    if transcript.reported_drops > 0 {
        problems.push(format!("{} chunk(s) dropped", transcript.reported_drops));
    }
    if transcript.filtered > 0 {
        problems.push(format!("{} chunk(s) filtered", transcript.filtered));
    }
    if !transcript.flush_complete {
        problems.push("delivery did not report a complete flush".to_owned());
    }
    match transcript.status.as_deref() {
        Some("completed" | "failed" | "cancelled") | None => {}
        Some(status) => problems.push(format!("the invocation is {status}")),
    }
    (!problems.is_empty()).then(|| {
        format!(
            "note: output of {} may be incomplete: {}\n",
            short_invocation_id(invocation_id),
            problems.join("; ")
        )
    })
}
