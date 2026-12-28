//! Whether a write that set the last passing compile aside stopped before putting it back.

use crate::compile_command::_helpers::artifacts::failed_output;
use std::path::Path;

/// Whether a write that set the last passing compile aside stopped before putting it back.
#[inline]
pub fn interrupted_write(target: &Path) -> bool {
    failed_output::interrupted_write(target)
}
