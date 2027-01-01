use tempfile::TempDir;

/// A project folder holding `files`, each a path relative to the root and its text.
pub(super) fn project_with(files: &[(&str, &str)]) -> TempDir {
    let directory = TempDir::new().expect("temporary directory");
    for (path, text) in files {
        let full = directory.path().join(path);
        std::fs::create_dir_all(full.parent().expect("a parent folder")).expect("folders");
        std::fs::write(full, text).expect("file written");
    }
    directory
}
