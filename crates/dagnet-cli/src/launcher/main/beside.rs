use std::path::{Path, PathBuf};

/// The file `name` beside this program or beside the file it links to.
#[must_use]
pub fn beside(program: &Path, name: &str) -> Option<PathBuf> {
    let resolved = std::fs::canonicalize(program).unwrap_or_else(|_| program.to_path_buf());
    [program, resolved.as_path()]
        .into_iter()
        .filter_map(Path::parent)
        .map(|directory| directory.join(name))
        .find(|candidate| candidate.is_file())
}
