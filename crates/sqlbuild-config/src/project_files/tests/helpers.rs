use crate::project_files::main::combined_project::combined_project;
use crate::project_files::models::CombinedProject;
use dagnet_discovery::toml::main::load_toml::load_toml;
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

/// The project in `directory` joined with its configuration folder.
pub(super) fn combine(directory: &TempDir) -> Result<CombinedProject, String> {
    let text = std::fs::read_to_string(directory.path().join("sqlbuild_project.toml"))
        .expect("project file");
    combined_project(
        directory.path(),
        &text,
        load_toml(&text).expect("project TOML"),
    )
}

/// A project folder holding `files` and each symbolic link in `links`, by its path and target.
#[cfg(unix)]
pub(super) fn project_with_links(files: &[(&str, &str)], links: &[(&str, &str)]) -> TempDir {
    let directory = project_with(files);
    for (link, target) in links {
        std::os::unix::fs::symlink(target, directory.path().join(link)).expect("link created");
    }
    directory
}
