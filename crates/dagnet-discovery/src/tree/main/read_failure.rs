//! Python's `OSError` for a refused file read on this platform.

use crate::tree::_helpers::os_failures::os_read_failure;
use crate::tree::models::ReadFailure;

/// Python's `OSError` for a refused file read on this platform.
pub fn read_failure(error: &std::io::Error) -> ReadFailure {
    os_read_failure(error.raw_os_error(), error.to_string(), cfg!(windows))
}
