use std::collections::BTreeSet;
use std::path::Path;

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
    let mut names: BTreeSet<String> = BTreeSet::new();
    let mut pending: Vec<std::path::PathBuf> = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(&directory).expect("read directory").flatten() {
            let path = entry.path();
            let relative: String = path
                .strip_prefix(root)
                .expect("inside root")
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<String>>()
                .join("/");
            let is_dir: bool = path.is_dir();
            pending.extend(is_dir.then(|| path.clone()));
            names.extend((!is_dir).then_some(relative));
        }
    }
    names
}

/// The snapshot ID of a test copy's index.
pub(crate) fn snapshot(index: usize) -> Uuid {
    Uuid::from_u128(u128::try_from(index).expect("index") + 1)
}
