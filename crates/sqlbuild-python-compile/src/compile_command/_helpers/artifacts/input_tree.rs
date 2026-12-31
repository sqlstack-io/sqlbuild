//! Speculative writes contain only attached SQL. The normal writer owns the final request.

use crate::compile_command::_helpers::artifacts::artifact_batch::{platform_lines, sql_artifact};
use crate::compile_command::_helpers::artifacts::target_writer::native_model_output_path;
use sqlbuild_cache::digest::main::bytes_digest::bytes_digest;
use sqlbuild_python_project::compiled_project::models::NativeCompiledProject;
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

pub(crate) fn input_files(
    project: &NativeCompiledProject,
    root: &Path,
) -> Option<Vec<(PathBuf, Vec<u8>)>> {
    let mut files = Vec::with_capacity(project.inputs().len() + project.audits().len());
    let mut push = |path: PathBuf, sql: &str| {
        if !path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        {
            return None;
        }
        files.push((root.join(path), platform_lines(sql_artifact(sql))));
        Some(())
    };
    for model in project.inputs() {
        let relative = model.host.model_file.get().native_posix_path()?;
        push(
            native_model_output_path(Path::new(""), relative),
            &model.query_sql,
        )?;
    }
    for audit in project.audits() {
        let attached = &audit.attached;
        let mut path = PathBuf::from(sqlbuild_core::constants::AUDITS_PATH);
        let name = attached.compiled_name();
        if let Some(target) = &attached.target {
            path.push("generic");
            path.push(&target.name);
            if let Some(column) = &target.column {
                path.push(format!("{name}__{column}.sql"));
            } else {
                path.push(format!("{name}.sql"));
            }
        } else {
            path.push("singular");
            path.push(format!("{name}.sql"));
        }
        push(path, &attached.sql_body)?;
    }
    Some(files)
}

/// Only adopt a complete, unmodified tree. Functions and tests stay on the ordinary path.
pub(crate) fn adopt(
    root: &Path,
    compiled: &Path,
    files: &[(PathBuf, Vec<u8>)],
) -> std::io::Result<bool> {
    if compiled.try_exists()? || !root.symlink_metadata()?.is_dir() {
        return Ok(false);
    }
    let mut expected = HashMap::with_capacity(files.len());
    for (path, contents) in files {
        let Ok(relative) = path.strip_prefix(compiled) else {
            return Ok(false);
        };
        if expected.insert(relative, contents).is_some() {
            return Ok(false);
        }
    }
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let path = entry.path();
            let kind = entry.file_type()?;
            if kind.is_dir() {
                pending.push(path);
                continue;
            }
            let Some(contents) = path
                .strip_prefix(root)
                .ok()
                .and_then(|key| expected.remove(key))
            else {
                return Ok(false);
            };
            if !kind.is_file() || bytes_digest(&fs::read(path)?) != bytes_digest(contents) {
                return Ok(false);
            }
        }
    }
    if !expected.is_empty() || compiled.try_exists()? {
        return Ok(false);
    }
    fs::rename(root, compiled)?;
    Ok(true)
}
