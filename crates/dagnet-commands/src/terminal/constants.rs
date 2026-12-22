/// CPython's default buffer size for a piped stdout.
pub(crate) const PYTHON_STDOUT_BUFFER_SIZE: usize = 8192;

pub(crate) const BROKEN_PIPE_EXCEPTION: &str = "BrokenPipeError: [Errno 32] Broken pipe";

/// What Python prints when the final flush of a lost stdout fails, and the status it exits with.
pub(crate) const EXIT_FLUSH_FAILURE: &str =
    "Exception ignored in: <_io.TextIOWrapper name='<stdout>' mode='w' encoding='utf-8'>";

pub(crate) const EXIT_FLUSH_FAILURE_STATUS: i32 = 120;

pub const UNCAUGHT_EXCEPTION_STATUS: i32 = 1;

/// Bound piped terminal input independently of the credential owner's password policy.
pub(crate) const PASSWORD_INPUT_BYTES: u64 = 4096;
/// Return to the start of the line and erase it: a child's spinner may be drawn there.
pub(crate) const CLEAR_TERMINAL_LINE: &str = "\r\u{1b}[K";
