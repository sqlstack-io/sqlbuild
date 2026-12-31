//! Positions in authored declaration files, and the discovery failure that points at one.

use crate::models::{DiscoveryFailure, FailureKind};
use dagnet_project::orchestration_files::errors::FileError;
use dagnet_project::orchestration_files::models::FilePosition;

/// The 1-based line and character column of byte `offset` in `text`.
pub(crate) fn position(text: &str, offset: usize) -> FilePosition {
    let before: &str = &text[..offset.min(text.len())];
    let line_start: usize = before.rfind('\n').map_or(0, |index| index + 1);
    FilePosition {
        line: before.matches('\n').count() + 1,
        column: before[line_start..].chars().count() + 1,
    }
}

/// A `kind` failure at `error`'s position in the file at `path`, with its help.
pub(crate) fn positioned_failure(
    kind: FailureKind,
    path: &str,
    error: FileError,
) -> DiscoveryFailure {
    let FilePosition { line, column } = error.position;
    DiscoveryFailure {
        kind,
        message: format!("{path}:{line}:{column}: {}", error.message),
        help: error.help,
    }
}
