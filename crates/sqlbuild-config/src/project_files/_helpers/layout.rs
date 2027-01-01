//! Find the configuration folder and the files of each category in it.

use crate::project_files::constants::{CATEGORIES, CONFIG_DIR_KEY, TOML_EXTENSION};
use crate::project_files::models::CategoryFile;
use dagnet_discovery::models::ConfigValue;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;
use sqlbuild_core::slash_paths::main::slash_relative_path::slash_relative_path;
use std::path::{Component, Path, PathBuf};

fn outside_project() -> String {
    format!(
        "{PROJECT_CONFIG_FILENAME} sets {CONFIG_DIR_KEY} to a path outside the project; \
         {CONFIG_DIR_KEY} must be a relative path inside the project folder"
    )
}

/// The folder `config_dir` names, by its label and path, or `None` when the key is absent.
pub(crate) fn config_folder(
    root: &Path,
    project: &ConfigValue,
) -> Result<Option<(String, PathBuf)>, String> {
    let Some(value) = project.get(CONFIG_DIR_KEY) else {
        return Ok(None);
    };
    let ConfigValue::String(text) = value else {
        return Err(format!(
            "{PROJECT_CONFIG_FILENAME} sets {CONFIG_DIR_KEY} to a value that is not a string; \
             set it to a folder path such as \"config\""
        ));
    };
    let relative = Path::new(text.trim());
    let inside = !text.trim().is_empty()
        && relative
            .components()
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
    if !inside {
        return Err(outside_project());
    }
    let folder = root.join(relative);
    if !folder.is_dir() {
        return Err(format!(
            "{PROJECT_CONFIG_FILENAME} sets {CONFIG_DIR_KEY} = \"{text}\", but {} is not a \
             folder in the project; create it or remove {CONFIG_DIR_KEY}",
            slash_relative_path(&folder, root)
        ));
    }
    let (Ok(resolved), Ok(resolved_root)) = (folder.canonicalize(), root.canonicalize()) else {
        return Err(outside_project());
    };
    if !resolved.starts_with(resolved_root) {
        return Err(outside_project());
    }
    Ok(Some((slash_relative_path(&folder, root), folder)))
}

fn sorted_entries(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = std::fs::read_dir(folder)
        .map_err(|error| format!("could not read {}: {error}", folder.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| !hidden(path))
        .collect();
    paths.sort();
    Ok(paths)
}

fn hidden(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with('.'))
}

fn category_named(name: &str) -> Option<&'static str> {
    CATEGORIES
        .iter()
        .map(|(category, _)| *category)
        .find(|category| *category == name)
}

fn category_names() -> String {
    CATEGORIES
        .iter()
        .map(|(category, _)| *category)
        .collect::<Vec<_>>()
        .join(", ")
}

fn unknown_category(root: &Path, path: &Path) -> String {
    format!(
        "{} is not a configuration category; the folder holds only {} (as a .toml file or a \
         folder), and every other section stays in {PROJECT_CONFIG_FILENAME}",
        slash_relative_path(path, root),
        category_names()
    )
}

fn toml_files_below(root: &Path, folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut pending: Vec<PathBuf> = vec![folder.to_path_buf()];
    while let Some(current) = pending.pop() {
        for path in sorted_entries(&current)? {
            if path.is_symlink() && path.is_dir() {
                return Err(format!(
                    "{} links to another folder; a category folder holds only .toml files and \
                     folders",
                    slash_relative_path(&path, root)
                ));
            } else if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ext| ext == TOML_EXTENSION) {
                files.push(path);
            } else {
                return Err(format!(
                    "{} is not a .toml file; a category folder holds only .toml files",
                    slash_relative_path(&path, root)
                ));
            }
        }
    }
    files.sort_by_key(|path| slash_relative_path(path, root));
    Ok(files)
}

fn category_of(root: &Path, path: &Path) -> Result<&'static str, String> {
    let is_file = path.is_file();
    let name = if is_file {
        path.extension()
            .filter(|ext| *ext == TOML_EXTENSION)
            .and(path.file_stem())
    } else {
        path.file_name()
    };
    name.and_then(|name| category_named(&name.to_string_lossy()))
        .ok_or_else(|| unknown_category(root, path))
}

/// Every category file in `folder`, in category order and then path order.
pub(crate) fn category_files(root: &Path, folder: &Path) -> Result<Vec<CategoryFile>, String> {
    let mut found: Vec<(&'static str, PathBuf)> = Vec::new();
    for path in sorted_entries(folder)? {
        let category = category_of(root, &path)?;
        if let Some((_, other)) = found.iter().find(|(seen, _)| *seen == category) {
            return Err(format!(
                "{} and {} both hold {category}; keep {category} in one of them",
                slash_relative_path(other, root),
                slash_relative_path(&path, root)
            ));
        }
        found.push((category, path));
    }
    let mut files: Vec<CategoryFile> = Vec::new();
    for (category, _) in CATEGORIES {
        let Some((_, path)) = found.iter().find(|(seen, _)| *seen == category) else {
            continue;
        };
        let paths = if path.is_dir() {
            toml_files_below(root, path)?
        } else {
            vec![path.clone()]
        };
        files.extend(paths.into_iter().map(|path| CategoryFile {
            category,
            relative: slash_relative_path(&path, root),
            path,
        }));
    }
    Ok(files)
}
