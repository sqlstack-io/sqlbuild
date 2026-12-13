//! The files under `[git] since_include` paths at the merge base.

use crate::git_revisions::_helpers::included_paths::{BaseBlob, base_blobs, compared};
use crate::git_revisions::errors::GitRevisionError;
use crate::git_revisions::models::GitBase;

/// `(repository path, blob id)` of each file under `paths` at the merge base, sorted.
pub fn base_included_files(
    base: &GitBase,
    paths: &[String],
) -> Result<Vec<(String, String)>, GitRevisionError> {
    let blobs: Vec<BaseBlob> = base_blobs(base, paths)?;
    let mut files: Vec<(String, String)> = blobs
        .into_iter()
        .filter(compared)
        .map(|blob| (blob.path, blob.object))
        .collect();
    files.sort();
    Ok(files)
}
