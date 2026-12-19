//! Stage edits in a scratch copy, then commit with rollback, as `workspace.py` does.

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use dagnet_core::text::errors::TextDecodeError;
use dagnet_core::text::main::decode_text::decode_text;

use crate::refactoring::_helpers::edits::text_edits::apply_text_edits;
use crate::refactoring::_helpers::files::paths::{join, suffix};
use crate::refactoring::_helpers::scanning::chars::chars;
use crate::refactoring::constants::{
    COPIED_PROJECT_SUFFIXES, HIDDEN_PREFIX, IGNORED_PROJECT_DIRECTORIES, PYCACHE_DIRECTORY,
    WRITE_ERROR_CODE,
};
use crate::refactoring::errors::{RefactorError, RefactorErrorKind};
use crate::refactoring::models::FileChange;
use crate::refactoring::types::{Originals, ProjectText};

fn io_error(path: &Path, error: impl std::fmt::Display) -> RefactorError {
    RefactorError {
        kind: RefactorErrorKind::Io,
        code: String::new(),
        message: format!("{}: {error}", path.display()),
        help: None,
    }
}

/// Copy every file compilation can read, skipping build output and hidden directories.
pub(crate) fn copy_project_inputs(
    project_dir: &Path,
    staging_dir: &Path,
) -> Result<usize, RefactorError> {
    copy_directory(project_dir, project_dir, staging_dir)
}

fn copy_directory(root: &Path, current: &Path, staging_dir: &Path) -> Result<usize, RefactorError> {
    let mut entries: Vec<fs::DirEntry> = fs::read_dir(current)
        .map_err(|error| io_error(current, error))?
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(fs::DirEntry::file_name);
    let mut copied = 0;
    let mut directories: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_link = entry.file_type().is_ok_and(|kind| kind.is_symlink());
        if path.is_dir() {
            let ignored = name.starts_with(HIDDEN_PREFIX)
                || (current == root && IGNORED_PROJECT_DIRECTORIES.contains(&name.as_str()))
                || name == PYCACHE_DIRECTORY;
            if !ignored && !is_link {
                directories.push(path);
            }
            continue;
        }
        if !COPIED_PROJECT_SUFFIXES.contains(&suffix(&name)) || name.starts_with(HIDDEN_PREFIX) {
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .map_err(|error| io_error(&path, error))?;
        let destination = staging_dir.join(relative);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
        }
        fs::copy(&path, &destination).map_err(|error| io_error(&path, error))?;
        copied += 1;
    }
    for directory in directories {
        copied += copy_directory(root, &directory, staging_dir)?;
    }
    Ok(copied)
}

/// Each project `(POSIX path, text or UTF-8 error)` with `wanted` suffix, by path.
pub(crate) fn project_files_with_suffix(
    project_dir: &Path,
    wanted: &str,
) -> Result<Vec<ProjectText>, RefactorError> {
    let mut found: Vec<ProjectText> = Vec::new();
    let mut pending: Vec<PathBuf> = vec![project_dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_link = entry.file_type().is_ok_and(|kind| kind.is_symlink());
            if name.starts_with(HIDDEN_PREFIX) {
                continue;
            }
            if path.is_dir() {
                let ignored = (current == project_dir
                    && IGNORED_PROJECT_DIRECTORIES.contains(&name.as_str()))
                    || name == PYCACHE_DIRECTORY;
                if !ignored && !is_link {
                    pending.push(path);
                }
                continue;
            }
            if suffix(&name) != wanted {
                continue;
            }
            let Ok(relative) = path.strip_prefix(project_dir) else {
                continue;
            };
            let bytes: Vec<u8> = fs::read(&path).map_err(|error| io_error(&path, error))?;
            let text: Result<String, TextDecodeError> = decode_text(&bytes);
            let relative: Vec<String> = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect();
            found.push((relative.join("/"), text));
        }
    }
    found.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(found)
}

/// `Path.read_text(encoding="utf-8")`: strict UTF-8 with universal newlines.
fn read_text(path: &Path) -> Result<String, RefactorError> {
    let bytes = fs::read(path).map_err(|error| io_error(path, error))?;
    decode_text(&bytes).map_err(|_| io_error(path, "'utf-8' codec can't decode the file"))
}

/// The current text of every file a plan changes.
pub(crate) fn read_originals(
    project_dir: &Path,
    changes: &[FileChange],
) -> Result<Originals, RefactorError> {
    let mut originals: Originals = Vec::new();
    for change in changes {
        let text = read_text(&join(project_dir, &change.original_path))?;
        match originals
            .iter_mut()
            .find(|(path, _)| *path == change.original_path)
        {
            Some(entry) => entry.1 = text,
            None => originals.push((change.original_path.clone(), text)),
        }
    }
    Ok(originals)
}

fn original<'a>(originals: &'a Originals, path: &str) -> &'a str {
    originals
        .iter()
        .find(|(item, _)| item == path)
        .map(|(_, text)| text.as_str())
        .unwrap_or_default()
}

/// The new text of every changed file, keyed by its final path.
fn edited_contents(
    originals: &Originals,
    changes: &[FileChange],
) -> Result<Vec<(String, String)>, RefactorError> {
    changes
        .iter()
        .map(|change| {
            let text = chars(original(originals, &change.original_path));
            let edited: String = apply_text_edits(&text, &change.edits)?
                .into_iter()
                .collect();
            Ok((change.path.clone(), edited))
        })
        .collect()
}

fn contents_for<'a>(contents: &'a [(String, String)], path: &str) -> &'a str {
    contents
        .iter()
        .rev()
        .find(|(item, _)| item == path)
        .map(|(_, text)| text.as_str())
        .unwrap_or_default()
}

/// `Path.write_text`: text mode translates line breaks to the platform's.
fn write_text(path: &Path, contents: &str) -> Result<(), RefactorError> {
    let translated = if cfg!(windows) {
        contents.replace('\n', "\r\n")
    } else {
        contents.to_owned()
    };
    fs::write(path, translated).map_err(|error| io_error(path, error))
}

/// Moved sources no change writes to; staging and commit both remove them after every write.
pub(crate) fn vacated_paths(changes: &[FileChange]) -> Vec<&str> {
    let written: BTreeSet<&str> = changes.iter().map(|change| change.path.as_str()).collect();
    changes
        .iter()
        .filter(|change| change.moved())
        .map(|change| change.original_path.as_str())
        .filter(|source| !written.contains(source))
        .collect()
}

/// Apply a plan to the scratch copy, in the same order as the real write.
pub(crate) fn write_staged_changes(
    staging_dir: &Path,
    originals: &Originals,
    changes: &[FileChange],
) -> Result<(), RefactorError> {
    let contents = edited_contents(originals, changes)?;
    for change in changes {
        let target = join(staging_dir, &change.path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
        }
        write_text(&target, contents_for(&contents, &change.path))?;
    }
    for source in vacated_paths(changes) {
        let _ = fs::remove_file(join(staging_dir, source));
    }
    prune_emptied_directories(staging_dir, changes);
    Ok(())
}

/// Write a verified plan into the project, restoring every file if any write fails.
pub(crate) fn commit_changes(
    project_dir: &Path,
    originals: &Originals,
    changes: &[FileChange],
) -> Result<Vec<PathBuf>, RefactorError> {
    let current = read_originals(project_dir, changes)?;
    let changed: Vec<String> = changed_paths(originals, &current);
    if !changed.is_empty() || current.len() != originals.len() {
        return Err(RefactorError {
            kind: RefactorErrorKind::Write,
            code: WRITE_ERROR_CODE.to_owned(),
            message: format!(
                "files changed while the refactoring ran: {}",
                changed.join(", ")
            ),
            help: Some("nothing was written; run the command again".to_owned()),
        });
    }
    let contents = edited_contents(originals, changes)?;
    let (progress, result) = write_all(project_dir, changes, &contents);
    if let Err(error) = result {
        rollback(
            project_dir,
            originals,
            &progress.written,
            &progress.created_directories,
        );
        return Err(error);
    }
    prune_emptied_directories(project_dir, changes);
    Ok(progress.written)
}

/// Original paths whose text on disk differs from the planned original, sorted.
fn changed_paths(originals: &Originals, current: &[(String, String)]) -> Vec<String> {
    let mut changed: Vec<String> = originals
        .iter()
        .filter(|(path, text)| current_text(current, path) != Some(text))
        .map(|(path, _)| path.clone())
        .collect();
    changed.sort();
    changed
}

fn current_text<'a>(current: &'a [(String, String)], path: &str) -> Option<&'a String> {
    current
        .iter()
        .find(|(item, _)| item == path)
        .map(|(_, now)| now)
}

/// What a commit wrote before it finished or failed.
#[derive(Default)]
struct WriteProgress {
    created_directories: Vec<PathBuf>,
    written: Vec<PathBuf>,
}

fn write_all(
    project_dir: &Path,
    changes: &[FileChange],
    contents: &[(String, String)],
) -> (WriteProgress, Result<(), RefactorError>) {
    let mut progress = WriteProgress::default();
    let mut write = || -> Result<(), RefactorError> {
        for change in changes {
            let target = join(project_dir, &change.path);
            if let Some(parent) = target.parent() {
                progress
                    .created_directories
                    .extend(missing_directories(parent));
                fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
            }
            progress.written.push(target.clone());
            if !target.exists() {
                let source = join(project_dir, &change.original_path);
                fs::copy(&source, &target).map_err(|error| io_error(&source, error))?;
            }
            write_atomically(&target, contents_for(contents, &change.path))?;
        }
        for source in vacated_paths(changes) {
            let source = join(project_dir, source);
            fs::remove_file(&source).map_err(|error| io_error(&source, error))?;
        }
        Ok(())
    };
    let result = write();
    (progress, result)
}

/// Replace a text file atomically with a temporary file in its folder, keeping its mode.
fn write_atomically(path: &Path, contents: &str) -> Result<(), RefactorError> {
    let directory = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let permissions = fs::metadata(path)
        .map_err(|error| io_error(path, error))?
        .permissions();
    let mut temporary = tempfile::Builder::new()
        .prefix(&format!(".{file_name}."))
        .tempfile_in(directory)
        .map_err(|error| io_error(path, error))?;
    fs::set_permissions(temporary.path(), permissions).map_err(|error| io_error(path, error))?;
    temporary
        .write_all(contents.as_bytes())
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|error| io_error(path, error))?;
    temporary
        .persist(path)
        .map_err(|error| io_error(path, error.error))?;
    Ok(())
}

/// Remove folders a move left empty, walking up to the root.
pub(crate) fn prune_emptied_directories(root: &Path, changes: &[FileChange]) {
    for change in changes.iter().filter(|change| change.moved()) {
        let mut directory = join(root, &change.original_path);
        directory.pop();
        while directory != root
            && directory.is_dir()
            && fs::read_dir(&directory).is_ok_and(|mut entries| entries.next().is_none())
        {
            if fs::remove_dir(&directory).is_err() {
                break;
            }
            directory.pop();
        }
    }
}

fn rollback(
    project_dir: &Path,
    originals: &Originals,
    written: &[PathBuf],
    created_directories: &[PathBuf],
) {
    let original_paths: Vec<PathBuf> = originals
        .iter()
        .map(|(path, _)| join(project_dir, path))
        .collect();
    for path in written {
        if !original_paths.contains(path) {
            let _ = fs::remove_file(path);
        }
    }
    for (relative, text) in originals {
        let restored = join(project_dir, relative);
        if restored.exists() {
            let _ = write_atomically(&restored, text);
        } else {
            let _ = write_text(&restored, text);
        }
    }
    for directory in created_directories.iter().rev() {
        if directory.is_dir()
            && fs::read_dir(directory).is_ok_and(|mut entries| entries.next().is_none())
        {
            let _ = fs::remove_dir(directory);
        }
    }
}

fn missing_directories(path: &Path) -> Vec<PathBuf> {
    let mut missing: Vec<PathBuf> = Vec::new();
    let mut current = path.to_path_buf();
    while !current.exists() {
        missing.push(current.clone());
        if !current.pop() {
            break;
        }
    }
    missing.reverse();
    missing
}
