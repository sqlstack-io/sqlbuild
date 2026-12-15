//! The entries of one folder that the project layout does not allow.

use std::fs;
use std::path::{Path, PathBuf};

use sqlbuild_core::git_revisions::main::is_dependency_file::is_dependency_file;

use crate::project_layout::_helpers::ignored::IgnoreRules;
use crate::project_layout::constants::{
    DATABASE_COMPANION_SUFFIXES, DATABASE_FILE_SUFFIXES, HIDDEN_PREFIX, OUTPUT_DIRECTORIES,
    PYTHON_CACHE_DIRECTORY,
};
use crate::project_layout::models::{Checked, LayoutProblem};

/// The entries of one checked folder that the layout does not allow.
pub(crate) fn folder_problems(
    root: &Path,
    checked: &Checked<'_>,
    (ignored, extra): (&IgnoreRules, &[String]),
) -> Vec<LayoutProblem> {
    entry_problems(root, (checked, checked.folder), (ignored, extra))
}

/// The entries of `folder`, the checked folder or a folder on the way to an extra path, that the layout does not allow; inside the latter only that path is exempt.
fn entry_problems(
    root: &Path,
    (checked, folder): (&Checked<'_>, Option<&str>),
    (ignored, extra): (&IgnoreRules, &[String]),
) -> Vec<LayoutProblem> {
    let directory: PathBuf = folder.map_or(root.to_path_buf(), |name| root.join(name));
    let Ok(entries) = fs::read_dir(&directory) else {
        return Vec::new();
    };
    let mut problems: Vec<LayoutProblem> = Vec::new();
    let within_checked: bool = folder == checked.folder;
    for entry in entries.flatten() {
        let name: String = entry.file_name().to_string_lossy().into_owned();
        let is_dir: bool = fs::metadata(entry.path()).is_ok_and(|meta| meta.is_dir());
        let relative: String = folder.map_or(name.clone(), |folder| format!("{folder}/{name}"));
        let expected: bool = within_checked
            && if is_dir {
                checked.directories.contains(&name.as_str())
            } else {
                checked.files.contains(&name.as_str())
            };
        if expected
            || always_allowed(folder, &name, is_dir)
            || extra.contains(&relative)
            || ignored.is_ignored(&entry.path(), is_dir)
        {
            continue;
        }
        if is_dir && leads_to_extra(&relative, extra) {
            problems.extend(entry_problems(
                root,
                (checked, Some(&relative)),
                (ignored, extra),
            ));
            continue;
        }
        problems.push(LayoutProblem {
            path: if is_dir {
                format!("{relative}/")
            } else {
                relative
            },
            folder: checked.folder,
            allowed: allowed(checked),
        });
    }
    problems
}

/// Whether an extra path lies inside the folder `relative`, each of its parts a plain name.
fn leads_to_extra(relative: &str, extra: &[String]) -> bool {
    extra.iter().any(|path| {
        is_plain_path(path)
            && path
                .strip_prefix(relative)
                .and_then(|rest| rest.strip_prefix('/'))
                .is_some_and(|rest| !rest.is_empty())
    })
}

/// Whether every part of `path` is a plain name, with no empty, `.` or `..` part.
fn is_plain_path(path: &str) -> bool {
    path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

/// Hidden entries, bytecode caches, top-level output folders, database and Python dependency files.
fn always_allowed(folder: Option<&str>, name: &str, is_dir: bool) -> bool {
    if name.starts_with(HIDDEN_PREFIX) || name == PYTHON_CACHE_DIRECTORY {
        return true;
    }
    if folder.is_some() {
        return false;
    }
    if is_dir {
        OUTPUT_DIRECTORIES.contains(&name)
    } else {
        is_database_file(name) || is_dependency_file(name)
    }
}

/// A local database file, or the log, shared-memory or journal file beside one.
fn is_database_file(name: &str) -> bool {
    let base: &str = DATABASE_COMPANION_SUFFIXES
        .iter()
        .find_map(|suffix| name.strip_suffix(suffix))
        .unwrap_or(name);
    DATABASE_FILE_SUFFIXES
        .iter()
        .any(|suffix| base.ends_with(suffix))
}

/// The folders `checked` may hold, as the help lists them.
fn allowed(checked: &Checked<'_>) -> Vec<String> {
    checked
        .directories
        .iter()
        .map(|name| match checked.folder {
            Some(folder) => format!("{folder}/{name}/"),
            None => format!("{name}/"),
        })
        .collect()
}
