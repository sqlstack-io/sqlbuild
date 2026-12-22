use crate::argv::models::Stream;
use crate::terminal::constants::{
    BROKEN_PIPE_EXCEPTION, CLEAR_TERMINAL_LINE, PYTHON_STDOUT_BUFFER_SIZE,
};
use crate::terminal::main::error_description::error_description;
use crate::terminal::models::LostStdout;
use std::io::{self, IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};
/// Whether a child that may draw a spinner line shares this process's terminal.
pub(crate) static TERMINAL_SHARED: AtomicBool = AtomicBool::new(false);

/// `\n` as a Python text stream writes it on this platform.
pub(crate) fn console_bytes(text: &str) -> Vec<u8> {
    if cfg!(windows) {
        text.replace('\n', "\r\n").into_bytes()
    } else {
        text.as_bytes().to_vec()
    }
}

pub(crate) fn write_stream(stream: Stream, bytes: &[u8]) -> io::Result<()> {
    let shared = TERMINAL_SHARED.load(Ordering::Relaxed);
    match stream {
        Stream::Stdout => {
            let mut output = io::stdout().lock();
            output.write_all(line_reset(shared, output.is_terminal()))?;
            output.write_all(bytes).and_then(|()| output.flush())
        }
        Stream::Stderr => {
            let mut output = io::stderr().lock();
            output.write_all(line_reset(shared, output.is_terminal()))?;
            output.write_all(bytes).and_then(|()| output.flush())
        }
    }
}

/// The last line of the traceback Python prints for a failed write.
fn exception_line(error: &io::Error) -> String {
    if error.kind() == io::ErrorKind::BrokenPipe {
        return BROKEN_PIPE_EXCEPTION.to_owned();
    }
    match error.raw_os_error() {
        Some(errno) => format!("OSError: [Errno {errno}] {}", error_description(error)),
        None => format!("OSError: {error}"),
    }
}

/// CPython's 8 KiB stdout buffer keeps up to half until exit, drops more, and fails a full write.
pub(crate) fn lost_stdout(total: usize, error: &io::Error) -> LostStdout {
    if total >= PYTHON_STDOUT_BUFFER_SIZE {
        LostStdout::Raised(exception_line(error))
    } else if total <= PYTHON_STDOUT_BUFFER_SIZE / 2 {
        LostStdout::AtExit(exception_line(error))
    } else {
        LostStdout::Dropped
    }
}

/// What a write prints first: on a terminal a child shares, the erase of its spinner line.
pub(crate) fn line_reset(shared: bool, terminal: bool) -> &'static [u8] {
    if shared && terminal {
        CLEAR_TERMINAL_LINE.as_bytes()
    } else {
        b""
    }
}
