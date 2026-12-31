//! Stat identity of the artifacts a compile leaves in target/.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use rayon::iter::{IntoParallelRefIterator, ParallelIterator};

use crate::project_reuse::_helpers::files::file_digest;
use crate::project_reuse::constants::FAILED_COMPILED_DIRECTORY_NAME;
use crate::project_reuse::models::{CompileRecord, RecordedArtifact, ReuseRules};
use crate::project_snapshot::main::stamp_path::stamp_path;
use crate::project_snapshot::models::PathStamp;

type Stamps = BTreeMap<String, PathStamp>;

fn path_stamp(path: &str) -> Option<PathStamp> {
    let mut stamp: PathStamp = stamp_path(Path::new(path))?;
    path.clone_into(&mut stamp.relative_path);
    Some(stamp)
}

fn compiled_root(project_dir: &Path, rules: &ReuseRules) -> PathBuf {
    project_dir.join(&rules.compiled_root)
}

/// The failed-compile directory beside the compiled directory.
fn failed_root(project_dir: &Path, rules: &ReuseRules) -> PathBuf {
    compiled_root(project_dir, rules).with_file_name(FAILED_COMPILED_DIRECTORY_NAME)
}

#[derive(Default)]
struct DirectorySnapshot {
    directories: Vec<PathBuf>,
    files: Vec<(String, PathStamp)>,
}

fn snapshot_directory(directory: &Path, root: bool) -> Option<DirectorySnapshot> {
    let mut batch = DirectorySnapshot::default();
    let entries = match std::fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if root && error.kind() == std::io::ErrorKind::NotFound => return Some(batch),
        Err(_) => return None,
    };
    for entry in entries {
        let Ok(entry) = entry else { return None };
        let path: PathBuf = entry.path();
        let Ok(kind) = entry.file_type() else {
            return None;
        };
        if kind.is_dir() {
            batch.directories.push(path);
        } else {
            batch.files.push(keyed_stamp(&path.to_string_lossy())?);
        }
    }
    Some(batch)
}

/// Stat each level in parallel. Only the two roots may be absent from a complete walk.
fn snapshot_target_files(
    project_dir: &Path,
    extra_paths: &[&str],
    rules: &ReuseRules,
) -> Option<Stamps> {
    let mut stamps: Stamps = BTreeMap::new();
    let mut pending: Vec<PathBuf> = vec![
        compiled_root(project_dir, rules),
        failed_root(project_dir, rules),
    ];
    let mut roots = true;
    while !pending.is_empty() {
        let batches: Vec<DirectorySnapshot> = pending
            .par_iter()
            .map(|path| snapshot_directory(path, roots))
            .collect::<Option<_>>()?;
        roots = false;
        pending.clear();
        for batch in batches {
            pending.extend(batch.directories);
            stamps.extend(batch.files);
        }
    }
    stamps.extend(extra_paths.iter().copied().filter_map(keyed_stamp));
    Some(stamps)
}

fn keyed_stamp(path: &str) -> Option<(String, PathStamp)> {
    let stamp: PathStamp = path_stamp(path)?;
    Some((path.to_owned(), stamp))
}

/// The whole compiled tree plus extra paths, or only the given paths.
fn target_stamps(
    project_dir: &Path,
    paths: &[&str],
    tree: bool,
    rules: &ReuseRules,
) -> Option<Stamps> {
    if !tree {
        return Some(paths.iter().copied().filter_map(keyed_stamp).collect());
    }
    let prefixes: [String; 2] = tree_prefixes(project_dir, rules);
    let extra: Vec<&str> = paths
        .iter()
        .copied()
        .filter(|path| !in_trees(path, &prefixes))
        .collect();
    snapshot_target_files(project_dir, &extra, rules)
}

/// The compiled and failed-compile directories, each with a trailing separator.
fn tree_prefixes(project_dir: &Path, rules: &ReuseRules) -> [String; 2] {
    [
        compiled_root(project_dir, rules),
        failed_root(project_dir, rules),
    ]
    .map(|root| format!("{}{}", root.to_string_lossy(), std::path::MAIN_SEPARATOR))
}

/// Whether `path` is under one of the `prefixes` directories.
fn in_trees(path: &str, prefixes: &[String]) -> bool {
    prefixes
        .iter()
        .any(|prefix| path.starts_with(prefix.as_str()))
}

/// Whether `stamp` shows what this compile left there, and whether that read its content.
fn matches_recorded(
    stamp: &PathStamp,
    artifact: &RecordedArtifact,
    since_ns: i64,
    rules: &ReuseRules,
) -> (bool, bool) {
    match artifact {
        RecordedArtifact::Kept { size, mtime_ns } => {
            (stamp.size == *size && stamp.mtime_ns == *mtime_ns, false)
        }
        RecordedArtifact::Written { digest } => {
            if stamp.mtime_ns.max(stamp.ctime_ns) < since_ns - rules.racy_window_ns {
                return (true, false);
            }
            let read: Option<String> = file_digest(Path::new(&stamp.relative_path));
            (read.as_deref() == Some(digest), true)
        }
    }
}

/// Each expected artifact's stamp: vouched when kept as vouched for, otherwise read.
fn vouched_stamps(expected: &BTreeMap<&str, &RecordedArtifact>, vouched: &[PathStamp]) -> Stamps {
    let vouched: HashMap<&str, &PathStamp> = vouched
        .iter()
        .filter(|stamp| expected.contains_key(stamp.relative_path.as_str()))
        .map(|stamp| (stamp.relative_path.as_str(), stamp))
        .collect();
    expected
        .iter()
        .filter_map(|(path, artifact)| match artifact {
            RecordedArtifact::Kept { size, mtime_ns } => match vouched.get(path) {
                Some(stamp) if stamp.size == *size && stamp.mtime_ns == *mtime_ns => {
                    Some(((*path).to_owned(), (*stamp).clone()))
                }
                _ => keyed_stamp(path),
            },
            RecordedArtifact::Written { .. } => keyed_stamp(path),
        })
        .collect()
}

/// Stamp this compile's artifacts, or `None` when any changed since it wrote them.
pub(crate) fn verified_target_files(
    project_dir: &Path,
    record: &CompileRecord,
    since_ns: i64,
    rules: &ReuseRules,
) -> Option<Vec<PathStamp>> {
    let prefixes: [String; 2] = tree_prefixes(project_dir, rules);
    let dag_path: Option<&str> = record.dag_path.as_deref();
    let written: bool = record.artifacts_written;
    let tracked = |path: &str| in_trees(path, &prefixes) || Some(path) == dag_path;
    let expected: BTreeMap<&str, &RecordedArtifact> = record
        .artifacts
        .iter()
        .filter(|(path, _)| tracked(path))
        .map(|(path, artifact)| (path.as_str(), artifact))
        .collect();
    let paths: Vec<&str> = expected.keys().copied().collect();
    let mut stamps: Stamps = match &record.vouched_target_stamps {
        Some(vouched) => vouched_stamps(&expected, vouched),
        None => target_stamps(project_dir, &paths, written, rules)?,
    };
    if stamps.len() != expected.len() {
        return None;
    }
    let mut read_paths: Vec<&str> = Vec::new();
    for ((path, stamp), (expected_path, artifact)) in stamps.iter().zip(expected) {
        if path != expected_path {
            return None;
        }
        let (matched, read) = matches_recorded(stamp, artifact, since_ns, rules);
        if !matched {
            return None;
        }
        if read {
            read_paths.push(path.as_str());
        }
    }
    for path in read_paths {
        let restamped: Option<PathStamp> = path_stamp(path);
        if restamped.as_ref() != stamps.get(path) {
            return None;
        }
    }
    if let Some(kept) = &record.vouched_target_stamps {
        for stamp in kept {
            let path = &stamp.relative_path;
            if tracked(path) && !record.artifacts.contains_key(path) {
                stamps.insert(path.clone(), stamp.clone());
            }
        }
    }
    Some(stamps.into_values().collect())
}

/// Compare in the path order stored by `verified_target_files`, including additions to a written tree.
pub(crate) fn target_files_unchanged(
    stored: &[PathStamp],
    project_dir: &Path,
    tree: bool,
    rules: &ReuseRules,
) -> bool {
    let paths: Vec<&str> = stored
        .iter()
        .map(|stamp| stamp.relative_path.as_str())
        .collect();
    target_stamps(project_dir, &paths, tree, rules)
        .is_some_and(|current| current.values().eq(stored))
}
