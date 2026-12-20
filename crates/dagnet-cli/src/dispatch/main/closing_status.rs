//! The closing line after an incomplete-delivery notice, so the command's own outcome is the last word.

/// `<binary> <command>`'s outcome by exit code, naming the only thing a preceding notice affects; with nothing `affected`, as after a purely informational notice, success is reported plainly.
#[must_use]
pub fn closing_status(
    binary: &str,
    command: &str,
    exit_code: Option<i64>,
    affected: Option<&str>,
) -> String {
    match (exit_code, affected) {
        (Some(0), Some(affected)) => {
            format!("{binary} {command} completed successfully; only its {affected} is affected.\n")
        }
        (Some(0), None) => format!("{binary} {command} completed successfully.\n"),
        (Some(code), _) => format!("{binary} {command} failed with exit code {code}.\n"),
        (None, _) => format!("{binary} {command} failed.\n"),
    }
}
