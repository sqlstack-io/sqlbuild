//! Read category files and keep each category in one place.

use crate::project_files::_helpers::spans::{Lines, line_of, section_lines};
use crate::project_files::constants::CATEGORIES;
use crate::project_files::models::CategoryFile;
use dagnet_discovery::errors::ConfigError;
use dagnet_discovery::models::ConfigValue;
use dagnet_discovery::toml::main::load_toml::load_toml;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;

const BYTE_ORDER_MARK: char = '\u{feff}';

fn invalid_toml(file: &CategoryFile, error: &ConfigError) -> String {
    let position = match (error.line, error.column) {
        (Some(line), Some(column)) => format!(" (at line {line}, column {column})"),
        (Some(line), None) => format!(" (at line {line})"),
        _ => String::new(),
    };
    format!(
        "{} contains invalid TOML: {}{position}",
        file.relative, error.message
    )
}

/// `file`'s root table and the lines its sections start on.
pub(crate) fn parsed_file(file: &CategoryFile) -> Result<(ConfigValue, Lines), String> {
    let bytes = std::fs::read(&file.path)
        .map_err(|error| format!("could not read {}: {error}", file.relative))?;
    let text =
        String::from_utf8(bytes).map_err(|_| format!("{} is not UTF-8 text", file.relative))?;
    let text = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(&text);
    let document = load_toml(text).map_err(|error| invalid_toml(file, &error))?;
    Ok((document, section_lines(text)))
}

fn folder_home(files: &[CategoryFile], category: &str, folder: &str) -> String {
    let single = format!("{folder}/{category}.toml");
    if files.iter().any(|file| file.relative == single) {
        single
    } else {
        format!("{folder}/{category}/")
    }
}

/// Refuse a category set both in `sqlbuild_project.toml` and in the folder.
pub(crate) fn reject_two_places(
    (project, project_text): (&ConfigValue, &str),
    files: &[CategoryFile],
    folder: &str,
) -> Result<(), String> {
    let project_lines = section_lines(
        project_text
            .strip_prefix(BYTE_ORDER_MARK)
            .unwrap_or(project_text),
    );
    for (category, sections) in CATEGORIES {
        if !files.iter().any(|file| file.category == category) {
            continue;
        }
        if let Some(section) = sections
            .iter()
            .find(|section| project.get(section).is_some())
        {
            return Err(format!(
                "{PROJECT_CONFIG_FILENAME}:{} sets [{section}], and {} holds {category} too; \
                 set {category} in one place",
                line_of(&project_lines, &[section]),
                folder_home(files, category, folder)
            ));
        }
    }
    Ok(())
}
