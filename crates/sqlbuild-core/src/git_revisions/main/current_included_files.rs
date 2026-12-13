//! The tracked files under `[git] since_include` paths as the checkout has them.

use crate::git_revisions::_helpers::included_paths::{
    Ids, index_ids, regular_file, run, worktree_changes,
};
use crate::git_revisions::constants::CACHEINFO_BATCH;
use crate::git_revisions::errors::GitRevisionError;
use crate::git_revisions::models::GitBase;

/// `(repository path, blob id)` of each tracked file under `paths` with its checkout content, sorted.
pub fn current_included_files(
    base: &GitBase,
    paths: &[String],
) -> Result<Vec<(String, String)>, GitRevisionError> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let mut ids: Ids = index_ids(base, paths)?;
    let changed: Vec<String> = worktree_changes(base, paths)?;
    let present: Vec<&str> = changed
        .iter()
        .map(String::as_str)
        .filter(|path| regular_file(&base.repository_root, path))
        .collect();
    for path in &changed {
        ids.remove(path);
    }
    for batch in present.chunks(CACHEINFO_BATCH) {
        let mut hash: Vec<&str> = vec!["hash-object", "--"];
        hash.extend(batch);
        let objects: String = run(base, &hash)?;
        ids.extend(
            batch
                .iter()
                .zip(objects.lines())
                .map(|(path, object)| ((*path).to_owned(), object.to_owned())),
        );
    }
    Ok(ids.into_iter().collect())
}
