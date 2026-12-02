use std::collections::BTreeSet;
use std::path::Path;

use sqlbuild_cache::project_snapshot::main::snapshot_project_files::snapshot_project_files;
use sqlbuild_cache::project_snapshot::models::SnapshotRules;
use uuid::Uuid;

/// Write each file, relative to `root`, with its text.
pub(crate) fn write_files(root: &Path, files: &[(&str, &str)]) {
    for (relative, text) in files {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("create parent");
        std::fs::write(path, text).expect("write file");
    }
}

/// Every file below `root`, relative to it, with `/` separators.
pub(crate) fn file_names(root: &Path) -> BTreeSet<String> {
    snapshot_project_files(root, &SnapshotRules::default())
        .into_iter()
        .filter(|stamp| stamp.kind == "f")
        .map(|stamp| stamp.relative_path.replace('\\', "/"))
        .collect()
}

/// The snapshot ID of a test copy's index.
pub(crate) fn snapshot(index: usize) -> Uuid {
    Uuid::from_u128(u128::try_from(index).expect("index") + 1)
}
