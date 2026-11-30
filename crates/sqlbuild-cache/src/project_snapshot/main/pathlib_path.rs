use std::path::{Component, Path, PathBuf};

/// `Path(text)`: repeated separators, `.` parts and trailing separators dropped.
#[must_use]
pub fn pathlib_path(text: &Path) -> PathBuf {
    let path: PathBuf = text
        .components()
        .filter(|component| *component != Component::CurDir)
        .collect();
    if path.as_os_str().is_empty() {
        return PathBuf::from(".");
    }
    path
}
