use crate::argv::models::Stream;
use crate::terminal::main::finish_lost_stdout::finish_lost_stdout;
use crate::terminal::main::write_output::write_output;
use crate::terminal::models::LostStdout;
/// Print a rejected parse's writes; the exit status, as `finish_lost_stdout` settles it.
pub fn finish_rejected_parse(writes: &[(Stream, String)], code: i64) -> i32 {
    let writes: Vec<(Stream, &str)> = writes
        .iter()
        .map(|(stream, text)| (*stream, text.as_str()))
        .collect();
    let lost: Option<LostStdout> = write_output(&writes);
    finish_lost_stdout(lost.as_ref(), i32::try_from(code).unwrap_or(1))
}
