use crate::tree::main::rglob::rglob;
use crate::tree::models::ProjectTree;
use crate::tree::tests::test_types::GlobTestCase;
use std::fs;
use std::path::Path;

fn write_file(project: &Path, relative_path: &str) {
    let path = project.join(relative_path);
    fs::create_dir_all(path.parent().expect("parent directory")).expect("directories");
    fs::write(path, "MODEL ();\nSELECT 1").expect("file");
}

#[cfg(unix)]
fn link(project: &Path, (link, target): (&str, &str)) {
    std::os::unix::fs::symlink(project.join(target), project.join(link)).expect("symlink");
}

/// Build the case's project and glob `models/` for its suffix.
pub(super) fn globbed_paths(test_case: &GlobTestCase) -> Vec<String> {
    let project = tempfile::tempdir().expect("temporary project");
    test_case
        .files
        .iter()
        .for_each(|relative_path| write_file(project.path(), relative_path));
    test_case.directories.iter().for_each(|relative_path| {
        fs::create_dir_all(project.path().join(relative_path)).expect("directory")
    });
    #[cfg(unix)]
    test_case
        .links
        .iter()
        .for_each(|pair| link(project.path(), *pair));
    let tree = ProjectTree::new(project.path());
    rglob(&tree, "models", |entry| {
        entry.name.ends_with(test_case.suffix)
    })
    .expect("walk")
}

/// Walk `models/` through a junction `models/linked` to a directory holding `orders.sql`.
#[cfg(windows)]
pub(super) fn junction_walk() -> Vec<String> {
    let project = tempfile::tempdir().expect("temporary project");
    let target = project.path().join("elsewhere");
    fs::create_dir_all(&target).expect("target directory");
    fs::write(target.join("orders.sql"), "MODEL ();\nSELECT 1").expect("file");
    fs::create_dir_all(project.path().join("models")).expect("models directory");
    junction::create(&target, project.path().join("models").join("linked")).expect("junction");
    rglob(&ProjectTree::new(project.path()), "models", |entry| {
        entry.name.ends_with(".sql")
    })
    .expect("walk")
}

/// Python's code points for a segment whose raw name was listed on Windows or elsewhere.
pub(super) fn segment_points(segment: &str, windows: bool) -> Vec<u32> {
    crate::tree::_helpers::raw_names::segment_code_points_on(segment, windows)
}
