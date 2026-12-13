//! The tracked files under `[git] since_include` paths, at the merge base and in the checkout.

use std::collections::BTreeMap;
use std::path::Path;

use crate::git_revisions::_helpers::failures::export_failed;
use crate::git_revisions::_helpers::git_command::git_output;
use crate::git_revisions::constants::{
    BLOB_TYPE, GITLINK_MODE, LITERAL_PATHSPECS_ENV, OPTIONAL_LOCKS_ENV, SYMLINK_MODE,
};
use crate::git_revisions::errors::GitRevisionError;
use crate::git_revisions::models::GitBase;

/// One blob of the base tree: its mode, object id and repository path.
pub(crate) struct BaseBlob {
    pub(crate) mode: String,
    pub(crate) object: String,
    pub(crate) path: String,
}

/// `[(LITERAL_PATHSPECS_ENV, "1")]`, so `since_include` paths never act as globs.
pub(crate) fn literal() -> [(&'static str, &'static Path); 1] {
    [(LITERAL_PATHSPECS_ENV, Path::new("1"))]
}

/// One `ls-tree` line, `<mode> <type> <object>\t<path>`, when it names a blob.
fn base_blob(line: &str) -> Option<BaseBlob> {
    let (meta, path) = line.split_once('\t')?;
    let mut fields = meta.split(' ');
    let (mode, kind, object) = (fields.next()?, fields.next()?, fields.next()?);
    (kind == BLOB_TYPE).then(|| BaseBlob {
        mode: mode.to_owned(),
        object: object.to_owned(),
        path: path.to_owned(),
    })
}

/// Every blob under `paths` at the merge base; an absent path has none.
pub(crate) fn base_blobs(
    base: &GitBase,
    paths: &[String],
) -> Result<Vec<BaseBlob>, GitRevisionError> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let mut arguments: Vec<&str> =
        vec!["ls-tree", "-r", "-z", "--full-tree", &base.merge_base, "--"];
    arguments.extend(paths.iter().map(String::as_str));
    let listing: String = git_output(&base.repository_root, &arguments, &literal())
        .map_err(|failure| export_failed(base, failure.detail()))?;
    Ok(listing.split('\0').filter_map(base_blob).collect())
}

/// Whether a base blob takes part in change detection: symlinks hash differently in the checkout.
pub(crate) fn compared(blob: &BaseBlob) -> bool {
    blob.mode != SYMLINK_MODE
}

pub(crate) type Ids = BTreeMap<String, String>;

/// Read-only git: literal pathspecs, and no index refresh that would take the user's index lock.
pub(crate) fn environment() -> [(&'static str, &'static Path); 2] {
    [
        (LITERAL_PATHSPECS_ENV, Path::new("1")),
        (OPTIONAL_LOCKS_ENV, Path::new("0")),
    ]
}

pub(crate) fn run(base: &GitBase, arguments: &[&str]) -> Result<String, GitRevisionError> {
    git_output(&base.repository_root, arguments, &environment())
        .map_err(|failure| export_failed(base, failure.detail()))
}

/// The index's blob id of each tracked regular file under `paths`.
pub(crate) fn index_ids(base: &GitBase, paths: &[String]) -> Result<Ids, GitRevisionError> {
    let mut arguments: Vec<&str> = vec!["ls-files", "-s", "-z", "--"];
    arguments.extend(paths.iter().map(String::as_str));
    let listing: String = run(base, &arguments)?;
    Ok(listing
        .split('\0')
        .filter_map(|entry| {
            let (meta, path) = entry.split_once('\t')?;
            let mut fields = meta.split(' ');
            let (mode, object) = (fields.next()?, fields.next()?);
            (mode != SYMLINK_MODE && mode != GITLINK_MODE)
                .then(|| (path.to_owned(), object.to_owned()))
        })
        .collect())
}

/// The path of one `status --porcelain=v2` entry, which trimming cannot shift, when it differs.
pub(crate) fn changed_path(entry: &str) -> Option<&str> {
    let fields: usize = match entry.chars().next()? {
        '1' => 9,
        '2' => 10,
        'u' => 11,
        _ => return None,
    };
    let parts: Vec<&str> = entry.splitn(fields, ' ').collect();
    let worktree: char = parts.get(1)?.chars().nth(1)?;
    let path: &str = parts.last()?;
    (worktree != '.' || entry.starts_with('u')).then_some(path)
}

/// Tracked paths under `paths` whose checkout content differs from the index, as git compares them.
pub(crate) fn worktree_changes(
    base: &GitBase,
    paths: &[String],
) -> Result<Vec<String>, GitRevisionError> {
    let mut arguments: Vec<&str> = vec![
        "status",
        "--porcelain=v2",
        "-z",
        "--untracked-files=no",
        "--ignore-submodules=all",
        "--",
    ];
    arguments.extend(paths.iter().map(String::as_str));
    let listing: String = run(base, &arguments)?;
    let mut changed: Vec<String> = Vec::new();
    let mut entries = listing.split('\0');
    while let Some(entry) = entries.next() {
        if entry.starts_with('2') {
            entries.next();
        }
        changed.extend(changed_path(entry).map(str::to_owned));
    }
    Ok(changed)
}

/// Whether repository path `path` is a regular file in the checkout; deleted files and links are not.
pub(crate) fn regular_file(root: &Path, path: &str) -> bool {
    std::fs::symlink_metadata(root.join(path)).is_ok_and(|metadata| metadata.is_file())
}
