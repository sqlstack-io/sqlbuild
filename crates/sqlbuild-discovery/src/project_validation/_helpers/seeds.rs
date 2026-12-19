//! Python's `_validate_declared_seed_files`: every declared seed has one CSV whose header matches.

use std::collections::{HashMap, HashSet};

use dagnet_core::text::main::python_str_repr::python_str_repr;
use sqlbuild_config::project::main::snippet_help_text::snippet_help_text;

use crate::models::{DiscoveryFailure, FailureKind};
use crate::project_validation::_helpers::csv_header::csv_header;
use crate::project_validation::errors::HeaderError;
use crate::project_validation::models::{
    ProjectFacts, SeedEntryFact, SeedFileFact, ValidationFailure,
};
use dagnet_discovery::tree::main::read_failure::read_failure;

/// `csv.field_size_limit()` before any project changes it.
const DEFAULT_FIELD_LIMIT: usize = 131_072;
/// The CSV setting that drops the spaces after each delimiter.
const SKIP_INITIAL_SPACE_SETTING: &str = "skipinitialspace";

fn seed_error(message: String) -> ValidationFailure {
    DiscoveryFailure::new(FailureKind::Seed, message).into()
}

/// Reject undeclared, duplicate or mismatched seed CSVs in Python's order.
pub(crate) fn validate_declared_seed_files(facts: &ProjectFacts) -> Result<(), ValidationFailure> {
    let field_limit: usize = facts.csv_field_limit.unwrap_or(DEFAULT_FIELD_LIMIT);
    unique_seed_csv_names(&facts.seeds)?;
    let mut by_name: HashMap<&str, Vec<&SeedFileFact>> = HashMap::new();
    for seed in &facts.seeds {
        by_name.entry(&seed.file.name).or_default().push(seed);
    }
    let mut declared: HashSet<&str> = HashSet::new();
    for schema in &facts.schemas {
        for entry in &schema.seeds {
            declared.insert(&entry.name);
            let matching: &[&SeedFileFact] =
                by_name.get(entry.name.as_str()).map_or(&[], Vec::as_slice);
            match matching {
                [] => {
                    return Err(seed_error(format!(
                        "Seed declaration '{}' in {} has no matching CSV file under sql/seeds/",
                        entry.name, schema.path
                    )));
                }
                [seed] => seed_csv_header((entry, &schema.path), seed, field_limit)?,
                _ => {
                    let paths: Vec<&str> = matching
                        .iter()
                        .map(|seed| seed.file.path.as_str())
                        .collect();
                    return Err(seed_error(format!(
                        "Seed declaration '{}' matches multiple CSV files: {}",
                        entry.name,
                        paths.join(", ")
                    )));
                }
            }
        }
    }
    for seed in &facts.seeds {
        if !declared.contains(seed.file.name.as_str()) {
            return Err(seed_error(format!(
                "Seed CSV {} has no matching declaration for seed '{}' under sql/seeds/**/*.yml",
                seed.file.path, seed.file.name
            )));
        }
    }
    Ok(())
}

fn unique_seed_csv_names(seeds: &[SeedFileFact]) -> Result<(), ValidationFailure> {
    let mut seen: HashMap<&str, &str> = HashMap::new();
    for seed in seeds {
        if let Some(existing) = seen.get(seed.file.name.as_str()) {
            return Err(seed_error(format!(
                "Duplicate seed CSV name '{}' found: {existing}, {}. Seed CSV filenames must be \
                 unique under seeds/.",
                seed.file.name, seed.file.path
            )));
        }
        seen.insert(&seed.file.name, &seed.file.path);
    }
    Ok(())
}

/// Check `entry`'s CSV header; `declared_in` is the YAML file the entry is declared in.
fn seed_csv_header(
    (entry, declared_in): (&SeedEntryFact, &str),
    seed: &SeedFileFact,
    field_limit: usize,
) -> Result<(), ValidationFailure> {
    let unreadable = |failure| ValidationFailure::Unreadable {
        absolute_path: seed.absolute_path.clone(),
        failure,
    };
    let bytes: Vec<u8> =
        std::fs::read(&seed.absolute_path).map_err(|error| unreadable(read_failure(&error)))?;
    if let Some(error) = &entry.csv.dialect_error {
        return Err(ValidationFailure::CsvDialect(error.clone()));
    }
    let header: Vec<String> = match csv_header(&bytes, &entry.csv, field_limit) {
        Ok(header) => header,
        Err(HeaderError::Read(failure)) => return Err(unreadable(failure)),
        Err(HeaderError::Csv(message)) => return Err(ValidationFailure::Csv(message)),
    };
    let path: &str = &seed.file.path;
    if header.is_empty() {
        return Err(seed_error(format!("{path} must contain a CSV header row")));
    }
    let mut seen: HashSet<&str> = HashSet::new();
    for column in &header {
        if !seen.insert(column) {
            return Err(seed_error(format!(
                "{path} contains duplicate CSV header column '{column}'"
            )));
        }
    }
    if entry.csv.skipinitialspace != Some(true)
        && let Some(padded) = padded_columns(&header, &entry.columns)
    {
        let help: String = snippet_help_text(
            "to read the names without them",
            &format!("add this to seed '{}' in {declared_in}", entry.name),
            &[
                "csv_settings:".to_owned(),
                format!("  {SKIP_INITIAL_SPACE_SETTING}: true"),
            ],
        );
        return Err(seed_error(format!(
            "{path} header has leading spaces before {padded}; {help}"
        )));
    }
    if header != entry.columns {
        return Err(seed_error(format!(
            "{path} header {} does not match declared seed columns {} for '{}'",
            python_tuple_repr(&header),
            python_tuple_repr(&entry.columns),
            entry.name
        )));
    }
    Ok(())
}

/// The columns a header pads with leading spaces, named, when trimming them gives the declared header.
fn padded_columns(header: &[String], declared: &[String]) -> Option<String> {
    let trimmed = header.iter().map(|column| column.trim_start_matches(' '));
    if header.len() != declared.len() || !trimmed.eq(declared.iter().map(String::as_str)) {
        return None;
    }
    let padded: Vec<String> = header
        .iter()
        .filter(|column| column.starts_with(' '))
        .map(|column| format!("'{}'", column.trim_start_matches(' ')))
        .collect();
    match padded.as_slice() {
        [] => None,
        [column] => Some(format!("column {column}")),
        columns => Some(format!("columns {}", columns.join(", "))),
    }
}

/// Python's `repr` of a tuple of strings.
fn python_tuple_repr(items: &[String]) -> String {
    let parts: Vec<String> = items.iter().map(|item| python_str_repr(item)).collect();
    match parts.as_slice() {
        [single] => format!("({single},)"),
        _ => format!("({})", parts.join(", ")),
    }
}
