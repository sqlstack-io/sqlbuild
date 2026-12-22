use crate::argv::models::Stream;
use crate::terminal::_helpers::stream::{console_bytes, write_stream};
use crate::terminal::constants::{
    EXIT_FLUSH_FAILURE, EXIT_FLUSH_FAILURE_STATUS, UNCAUGHT_EXCEPTION_STATUS,
};
use crate::terminal::models::LostStdout;
/// Report lost stdout as Python does and return the exit status that results.
pub fn finish_lost_stdout(lost: Option<&LostStdout>, exit_code: i32) -> i32 {
    match lost {
        None | Some(LostStdout::Dropped) => exit_code,
        Some(LostStdout::AtExit(exception)) => {
            let text: String = format!("{EXIT_FLUSH_FAILURE}\n{exception}\n");
            drop(write_stream(Stream::Stderr, &console_bytes(&text)));
            EXIT_FLUSH_FAILURE_STATUS
        }
        Some(LostStdout::Raised(exception)) => {
            drop(write_stream(
                Stream::Stderr,
                &console_bytes(&format!("{exception}\n")),
            ));
            UNCAUGHT_EXCEPTION_STATUS
        }
    }
}
