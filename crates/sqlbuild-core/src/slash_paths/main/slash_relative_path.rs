//! `path` relative to `root` with `/` separators, or as given outside it.

use std::path::Path;

/// `path` relative to `root` with `/` separators, or as given outside it.
#[must_use]
pub fn slash_relative_path(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<String>>()
        .join("/")
}
