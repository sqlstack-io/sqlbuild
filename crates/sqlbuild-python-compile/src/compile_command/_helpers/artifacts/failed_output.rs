//! Where a compile that found errors leaves its output. The artifact writer always writes `target/compiled/` and the manifest files at the top of `target/`; these move them around that write, so `target/compiled/` and `target/manifest.json` keep the last passing compile and `target/compiled-failed/` holds the newest compile, its manifest included, when it found errors.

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
    artifact_moved_at, artifact_tree_moved_at, artifact_written_at,
};
use crate::compile_command::constants::{
    COMPILED_DIRECTORY_NAME, LAST_PASSING_DIRECTORY_NAME, LAST_PASSING_FILES_DIRECTORY_NAME,
};
use crate::compile_command::types::ArtifactRecorder;

/// The files at the top of `target/` that describe one compile.
const COMPILE_FILES: [&str; 2] = [MANIFEST_FILE, SEMANTIC_FILE];

/// `target/compiled/`, `target/compiled-failed/` and the last passing compile set aside during a write.
fn directories(target: &Path) -> (PathBuf, PathBuf, PathBuf) {
    (
        target.join(COMPILED_DIRECTORY_NAME),
        target.join(FAILED_COMPILED_DIRECTORY_NAME),
        target.join(LAST_PASSING_DIRECTORY_NAME),
    )
}

/// Where the last passing compile's manifest files wait while a compile that found errors writes its own.
fn files_aside(target: &Path) -> PathBuf {
    target.join(LAST_PASSING_FILES_DIRECTORY_NAME)
}

/// Set the last passing compile's manifest files aside, so the write of a compile that found errors cannot replace them. A file the last passing compile did not have is marked absent, so putting it back removes the one the write left.
fn set_files_aside(target: &Path) -> PyResult<()> {
    let aside: PathBuf = files_aside(target);
    std::fs::create_dir_all(&aside)?;
    for file in COMPILE_FILES {
        let written: PathBuf = target.join(file);
        if written.is_file() {
            std::fs::rename(&written, aside.join(file))?;
        } else {
            std::fs::write(absent_marker(&aside, file), b"")?;
        }
    }
    Ok(())
}

/// The marker saying the last passing compile had no `file`.
fn absent_marker(aside: &Path, file: &str) -> PathBuf {
    aside.join(format!("{file}.absent"))
}

/// Put each manifest file set aside back at the top of `target/`, or remove the one there when the last passing compile had none. The one the write left there first moves to `failed` when given, replacing an older failing compile's; the recorder follows each move. A file with nothing set aside is already back, so a put-back stopped part-way and repeated, or a set-aside stopped part-way, keeps every passing file.
fn restored_files(
    target: &Path,
    failed: Option<&Path>,
    (recorder, py): (ArtifactRecorder<'_>, Python<'_>),
) -> PyResult<()> {
    let aside: PathBuf = files_aside(target);
    if !aside.is_dir() {
        return Ok(());
    }
    for file in COMPILE_FILES {
        let (kept, absent): (PathBuf, PathBuf) = (aside.join(file), absent_marker(&aside, file));
        if !kept.is_file() && !absent.is_file() {
            continue;
        }
        let written: PathBuf = target.join(file);
        if let Some(failed) = failed {
            let moved: PathBuf = failed.join(file);
            unless_missing(std::fs::remove_file(&moved))?;
            if written.is_file() {
                std::fs::create_dir_all(failed)?;
                std::fs::rename(&written, &moved)?;
                artifact_moved_at(py, recorder, &written, &moved)?;
            }
        }
        if kept.is_file() {
            std::fs::rename(&kept, &written)?;
        } else {
            unless_missing(std::fs::remove_file(&written))?;
            unless_missing(std::fs::remove_file(&absent))?;
        }
    }
    removed(&aside)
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
    directories(target).2.is_dir() || files_aside(target).is_dir()
}

/// Before the write, put the output the writer should update at `target/compiled/`: the newest output when this compile found errors, and the last passing compile otherwise. A compile that found errors also sets the last passing compile's manifest files aside.
pub(crate) fn newest_output_at_compiled(
    target: &Path,
    analysis_failed: bool,
    delta: bool,
    py: Python<'_>,
) -> PyResult<()> {
    let (compiled, failed, aside) = directories(target);
    removed(&partial_copy(&aside))?;
    if aside.is_dir() {
        removed(&compiled)?;
        removed(&failed)?;
        std::fs::rename(&aside, &compiled)?;
    }
    restored_files(target, None, (None, py))?;
    if analysis_failed {
        set_files_aside(target)?;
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

/// After a write that stopped on an error, put back what `newest_output_at_compiled` set aside: the newest output, however far the write got, moves to `target/compiled-failed/`, the last passing compile returns to `target/compiled/`, and its manifest files return to the top of `target/` in place of any the write left.
pub(crate) fn undo_failed_write(target: &Path, py: Python<'_>) -> PyResult<()> {
    if directories(target).2.is_dir() {
        let _ = swapped_back(target)?;
    }
    restored_files(target, None, (None, py))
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

/// After a write that found errors, move the output to `target/compiled-failed/`, its manifest files included, and put the last passing compile back at `target/compiled/` and its manifest files back at the top of `target/`. The writer starts each failing model it wrote with its header; a model a delta compile did not rerun keeps the header it has, and any other failing model without one gets it here. The recorder follows each rewrite and the move, so compile reuse checks the files where they now are. Returns the failing models' files, relative to `target/compiled-failed/` and sorted.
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
    if swapped_back(target)? {
        artifact_tree_moved_at(py, recorder, &compiled, &failed)?;
    }
    restored_files(target, Some(&failed), (recorder, py))?;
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
                if root != &to {
                    stamp.relative_path = format!("{to}{rest}");
                }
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
