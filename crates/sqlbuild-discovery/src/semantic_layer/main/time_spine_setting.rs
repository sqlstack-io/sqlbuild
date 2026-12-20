//! `[semantic] time_spine` of `sqlbuild_project.toml`, read with where it is written.

use toml::Spanned;
use toml::de::{DeTable, DeValue};

use crate::_helpers::file_positions::position;
use crate::model_files::main::native_binds_schema::native_binds_schema;
use crate::model_files::main::native_declared_columns::native_declared_columns;
use crate::semantic_layer::constants::{
    MODEL_SCHEMA_KEY, SEMANTIC_KEY, TIME_SPINE_COLUMN_KEY, TIME_SPINE_GRANULARITY_KEY,
    TIME_SPINE_KEY, TIME_SPINE_MODEL_KEY,
};
use crate::semantic_layer::models::{ModelSource, TimeSpineSetting};

/// The text of `key` in `table`, unless it is missing or no string.
fn text_of(table: &DeTable<'_>, key: &str) -> Option<String> {
    match table.get(key).map(Spanned::get_ref) {
        Some(DeValue::String(text)) => Some(text.trim().to_owned()),
        _ => None,
    }
}

/// The time spine `project_text` sets, reported at its key in `project_file`; `None` when it sets none.
#[must_use]
pub fn time_spine_setting(
    (project_file, project_text): (&str, &str),
    sources: &[ModelSource],
) -> Option<TimeSpineSetting> {
    let Ok(document) = DeTable::parse(project_text) else {
        return None;
    };
    let Some(DeValue::Table(semantic)) = document.get_ref().get(SEMANTIC_KEY).map(Spanned::get_ref)
    else {
        return None;
    };
    let (key, value) = semantic.get_key_value(TIME_SPINE_KEY)?;
    let DeValue::Table(spine) = value.get_ref() else {
        return None;
    };
    let model: String = text_of(spine, TIME_SPINE_MODEL_KEY)?;
    let declared_columns: Vec<String> = sources
        .iter()
        .find(|source| {
            source.name == model && !native_binds_schema(&source.values, MODEL_SCHEMA_KEY)
        })
        .map(|source| native_declared_columns(&source.values, &source.path))
        .unwrap_or_default();
    Some(TimeSpineSetting {
        column: text_of(spine, TIME_SPINE_COLUMN_KEY)?,
        granularity: text_of(spine, TIME_SPINE_GRANULARITY_KEY)?,
        model,
        declared_columns,
        site: (
            project_file.to_owned(),
            position(project_text, key.span().start),
        ),
    })
}
