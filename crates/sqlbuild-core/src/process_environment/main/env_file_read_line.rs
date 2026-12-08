//! The line a run or a location's log gives the env file it read.

use crate::process_environment::main::env_file_marker::env_file_marker;
use crate::process_environment::main::env_file_shown::env_file_shown;

/// `Env file: .env (modified 2026-12-08T12:00:00Z)`, naming the file and when it changed, never a value or a hash; `None` when none was read.
#[must_use]
pub fn env_file_read_line() -> Option<String> {
    let marker = env_file_marker().filter(|marker| marker.loaded)?;
    let shown: String = env_file_shown()?;
    Some(match marker.modified {
        Some(modified) => format!("Env file: {shown} (modified {modified})\n"),
        None => format!("Env file: {shown}\n"),
    })
}
