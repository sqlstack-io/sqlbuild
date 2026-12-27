//! Where a compile that found errors leaves its output. The artifact writer always writes `target/compiled/`; these move directories around that write, so `target/compiled/` keeps the last passing compile and `target/compiled-failed/` holds the newest compile, when it found errors.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use sqlbuild_cache::project_reuse::constants::FAILED_COMPILED_DIRECTORY_NAME;
use sqlbuild_cache::project_snapshot::models::PathStamp;
use sqlbuild_core::full_compile::constants::PREVIOUS_COMPILE_ERRORS;
use sqlbuild_core::missing_files::main::unless_missing::unless_missing;
use sqlbuild_python_base::compile_context::main::delta::delta_unsupported::delta_unsupported;

use crate::compile_command::_helpers::artifacts::target_writer::{
    FAILED_HEADER, MANIFEST_FILE, SEMANTIC_FILE, error_lines, native_model_output_path,
};
use crate::compile_command::_helpers::invocation::reuse_recording::{
    artifact_tree_moved_at, artifact_written_at,
};
use crate::compile_command::constants::{COMPILED_DIRECTORY_NAME, LAST_PASSING_DIRECTORY_NAME};
use crate::compile_command::types::ArtifactRecorder;

/// `target/compiled/`, `target/compiled-failed/` and the last passing compile set aside during a write.
fn directories(target: &Path) -> (PathBuf, PathBuf, PathBuf) {
    (
        target.join(COMPILED_DIRECTORY_NAME),
        target.join(FAILED_COMPILED_DIRECTORY_NAME),
        target.join(LAST_PASSING_DIRECTORY_NAME),
    )
}

fn removed(directory: &Path) -> PyResult<()> {
    Ok(unless_missing(std::fs::remove_dir_all(directory))?)
}

/// `source` copied into `destination`, which must not exist, through a sibling that is renamed into place only once complete, so a stopped copy never stands in for `source`.
fn copied_whole(source: &Path, destination: &Path) -> PyResult<()> {
    let partial: PathBuf = partial_copy(destination);
    removed(&partial)?;
    if let Err(error) = copied(source, &partial) {
        removed(&partial)?;
        return Err(error);
    }
    Ok(std::fs::rename(&partial, destination)?)
}

/// Where `destination` is copied before it is renamed into place.
fn partial_copy(destination: &Path) -> PathBuf {
    let mut name: std::ffi::OsString = destination.as_os_str().to_owned();
    name.push(".partial");
    PathBuf::from(name)
}

/// `source` copied file by file into `destination`, which must not exist, keeping each file's modification time.
fn copied(source: &Path, destination: &Path) -> PyResult<()> {
    std::fs::create_dir_all(destination)?;
    for entry in std::fs::read_dir(source)? {
        let entry: std::fs::DirEntry = entry?;
        let to: PathBuf = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copied(&entry.path(), &to)?;
        } else {
            let _ = std::fs::copy(entry.path(), &to)?;
            std::fs::File::options()
                .write(true)
                .open(&to)?
                .set_modified(entry.metadata()?.modified()?)?;
        }
    }
    Ok(())
}

/// Whether a write that set the last passing compile aside stopped before putting it back. The next compile is then full, since `target/compiled/` may hold part of a compile that found errors.
pub(crate) fn interrupted_write(target: &Path) -> bool {
    directories(target).2.is_dir()
}

/// Before the write, put the output the writer should update at `target/compiled/`. A compile that found errors updates the newest output, which is `target/compiled-failed/` when the previous compile found errors, so files that did not change keep their stamps; a passing compile updates the last passing compile, whose unchanged files then keep their timestamps. When this compile found errors, the last passing compile is first set aside: moved when the failed output takes its place, and otherwise copied with its modification times, since the writer updates it. A last passing compile left aside by an interrupted write is restored first.
///
/// A passing delta compile after a compile that found errors falls back to a full compile: the delta may still fall back or find errors in a later round, and only the full compile's outcome decides what `target/compiled/` keeps.
pub(crate) fn newest_output_at_compiled(
    target: &Path,
    analysis_failed: bool,
    delta: bool,
) -> PyResult<()> {
    let (compiled, failed, aside) = directories(target);
    removed(&partial_copy(&aside))?;
    if aside.is_dir() {
        removed(&compiled)?;
        removed(&failed)?;
        std::fs::rename(&aside, &compiled)?;
    }
    if !failed.is_dir() {
        if analysis_failed && compiled.is_dir() {
            copied_whole(&compiled, &aside)?;
        }
    } else if analysis_failed {
        if compiled.is_dir() {
            std::fs::rename(&compiled, &aside)?;
        }
        std::fs::rename(&failed, &compiled)?;
    } else if delta {
        return Err(delta_unsupported(PREVIOUS_COMPILE_ERRORS));
    }
    Ok(())
}

/// After a write that stopped on an error, put back what `newest_output_at_compiled` set aside: the newest output, however far the write got, moves to `target/compiled-failed/` and the last passing compile returns to `target/compiled/`.
pub(crate) fn undo_failed_write(target: &Path) -> PyResult<()> {
    if directories(target).2.is_dir() {
        let _ = swapped_back(target)?;
    }
    Ok(())
}

/// Move the newest output from `target/compiled/` to `target/compiled-failed/`, and the last passing compile set aside back to `target/compiled/`; whether the newest output moved.
fn swapped_back(target: &Path) -> PyResult<bool> {
    let (compiled, failed, aside) = directories(target);
    removed(&failed)?;
    let moved: bool = compiled.is_dir();
    if moved {
        std::fs::rename(&compiled, &failed)?;
    }
    if aside.is_dir() {
        std::fs::rename(&aside, &compiled)?;
    }
    Ok(moved)
}

/// The header that starts each failing model's file, by the model's project-relative path: a line saying it is not buildable, then one line per error.
pub(crate) fn failed_headers(
    diagnostics: &Bound<'_, PyAny>,
    project_dir: &Bound<'_, PyAny>,
) -> PyResult<HashMap<String, String>> {
    Ok(error_lines(diagnostics, project_dir)?
        .into_iter()
        .map(|(relative_path, lines)| {
            (
                relative_path,
                format!("{FAILED_HEADER}\n{}\n", lines.join("\n")),
            )
        })
        .collect())
}

/// Start the model file at `path` with `header` unless it already starts with a failed header; whether the file exists.
pub(crate) fn marked_in_place(
    path: &Path,
    header: &str,
    recorder: ArtifactRecorder<'_>,
    py: Python<'_>,
) -> PyResult<bool> {
    let sql: String = match std::fs::read_to_string(path) {
        Ok(sql) => sql,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    if !sql.starts_with(FAILED_HEADER) {
        let marked: String = format!("{header}{sql}");
        std::fs::write(path, &marked)?;
        artifact_written_at(py, recorder, path, marked.as_bytes())?;
    }
    Ok(true)
}

/// After a write that found errors, move the output to `target/compiled-failed/` and put the last passing compile back at `target/compiled/`. A manifest no longer describes `target/`, so it is removed. The writer starts each failing model it wrote with its header; a model a delta compile did not rerun keeps the header it has, and any other failing model without one gets it here. The recorder follows each rewrite and the move, so compile reuse checks the files where they now are. Returns the failing models' files, relative to `target/compiled-failed/` and sorted.
pub(crate) fn moved_failed_output(
    target: &Path,
    (model_paths, headers): (&[String], &HashMap<String, String>),
    recorder: ArtifactRecorder<'_>,
    py: Python<'_>,
) -> PyResult<Vec<String>> {
    let (compiled, failed, _) = directories(target);
    let mut failing: Vec<String> = Vec::new();
    for relative_path in model_paths {
        let Some(header) = headers.get(relative_path) else {
            continue;
        };
        let path: PathBuf = native_model_output_path(&compiled, relative_path);
        if marked_in_place(&path, header, recorder, py)?
            && let Ok(relative) = path.strip_prefix(&compiled)
        {
            failing.push(
                relative
                    .to_string_lossy()
                    .replace(std::path::MAIN_SEPARATOR, "/"),
            );
        }
    }
    for file in [MANIFEST_FILE, SEMANTIC_FILE] {
        unless_missing(std::fs::remove_file(target.join(file)))?;
    }
    if swapped_back(target)? {
        artifact_tree_moved_at(py, recorder, &compiled, &failed)?;
    }
    failing.sort_unstable();
    Ok(failing)
}

/// The previous compile's artifact stamps, with each one under `target/compiled/` or `target/compiled-failed/` moved under the directory that now holds the newest output: `target/compiled-failed/` when it exists, and `target/compiled/` otherwise. The swaps around a write move the files a delta compile did not rewrite there unchanged, so the delta keeps vouching for them; a stamp of a file it rewrote then names the same path as the new write, which replaces it.
pub(crate) fn stamps_where_moved(target: &Path, stamps: Vec<PathStamp>) -> Vec<PathStamp> {
    let (compiled, failed, _) = directories(target);
    let newest: &Path = if failed.is_dir() { &failed } else { &compiled };
    let to: String = with_separator(newest);
    let roots: [String; 2] = [with_separator(&compiled), with_separator(&failed)];
    let mut moved: Vec<PathStamp> = Vec::with_capacity(stamps.len());
    for mut stamp in stamps {
        for root in &roots {
            if let Some(rest) = stamp.relative_path.strip_prefix(root.as_str()) {
                stamp.relative_path = format!("{to}{rest}");
                break;
            }
        }
        moved.push(stamp);
    }
    moved
}

/// `directory` with a trailing separator, as a prefix of the paths under it.
fn with_separator(directory: &Path) -> String {
    format!(
        "{}{}",
        directory.to_string_lossy(),
        std::path::MAIN_SEPARATOR
    )
}
