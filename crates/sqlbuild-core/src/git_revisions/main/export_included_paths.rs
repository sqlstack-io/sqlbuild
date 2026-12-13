//! Write the `[git] since_include` paths at the base commit into a directory laid out like the repository.

use std::path::{Path, PathBuf};

use crate::git_revisions::_helpers::failures::export_failed;
use crate::git_revisions::_helpers::git_command::git_output;
use crate::git_revisions::_helpers::included_paths::{BaseBlob, base_blobs};
use crate::git_revisions::constants::{CACHEINFO_BATCH, INDEX_FILE_ENV};
use crate::git_revisions::errors::GitRevisionError;
use crate::git_revisions::models::GitBase;

/// Stage `blobs` in the private index `index` and check them out below `destination`.
fn check_out(
    base: &GitBase,
    blobs: &[BaseBlob],
    (index, destination): (&Path, &Path),
) -> Result<(), GitRevisionError> {
    let root: &Path = &base.repository_root;
    let environment: [(&str, &Path); 1] = [(INDEX_FILE_ENV, index)];
    for batch in blobs.chunks(CACHEINFO_BATCH) {
        let entries: Vec<String> = batch
            .iter()
            .map(|blob| format!("{},{},{}", blob.mode, blob.object, blob.path))
            .collect();
        let mut arguments: Vec<&str> = vec!["update-index", "--add"];
        for entry in &entries {
            arguments.extend(["--cacheinfo", entry.as_str()]);
        }
        git_output(root, &arguments, &environment)
            .map_err(|failure| export_failed(base, failure.detail()))?;
    }
    let mut prefix: String = destination.to_string_lossy().replace('\\', "/");
    if !prefix.ends_with('/') {
        prefix.push('/');
    }
    let checkout: [&str; 4] = [
        "checkout-index",
        "--all",
        "--force",
        &format!("--prefix={prefix}"),
    ];
    git_output(root, &checkout, &environment)
        .map(|_| ())
        .map_err(|failure| export_failed(base, failure.detail()))
}

/// Write each file under `paths` at the merge base to `destination/<path>`; absent paths are skipped.
pub fn export_included_paths(
    base: &GitBase,
    paths: &[String],
    destination: &Path,
) -> Result<(), GitRevisionError> {
    let blobs: Vec<BaseBlob> = base_blobs(base, paths)?;
    if blobs.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(destination)
        .map_err(|error| export_failed(base, &error.to_string()))?;
    let index: PathBuf = destination.with_extension("included-index");
    let exported: Result<(), GitRevisionError> = check_out(base, &blobs, (&index, destination));
    let _ = std::fs::remove_file(&index);
    exported
}
