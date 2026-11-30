//! Compare a scenario `__expected__` CTE's listed columns with its model's output columns.

use sqlbuild_sqltext::sql_scan::main::dialect_lexical_syntax::dialect_lexical_syntax;

use crate::compiler::_helpers::sql_tests::expected_columns::{
    UnreadableColumns, expected_columns, normalized_identifier,
};
use crate::compiler::_helpers::sql_tests::rendering::sql_test_parser;
use crate::compiler::models::ScenarioExpectedColumns;

/// The columns an expected CTE lists and how they differ from the known model output; none when they can't be read, so the scenario compares rows by position.
#[must_use]
pub fn scenario_expected_columns(
    expected_sql: &str,
    dialect: Option<&str>,
    model_columns: Option<&[String]>,
) -> ScenarioExpectedColumns {
    let only_listed = |listed: Option<Vec<String>>| ScenarioExpectedColumns {
        listed,
        unlisted: Vec::new(),
        unknown: Vec::new(),
    };
    let Some(parser) = sql_test_parser(dialect) else {
        return only_listed(None);
    };
    let listed_columns: Vec<String> =
        match expected_columns(expected_sql, parser, &dialect_lexical_syntax(parser.name())) {
            Ok(columns) => columns,
            Err(UnreadableColumns::Unparsed { .. } | UnreadableColumns::Unnamed(_)) => {
                return only_listed(None);
            }
        };
    let Some(model_columns) = model_columns else {
        return only_listed(Some(listed_columns));
    };
    let listed_names: Vec<String> = listed_columns
        .iter()
        .map(|column| normalized_identifier(column))
        .collect();
    let model_names: Vec<String> = model_columns
        .iter()
        .map(|column| normalized_identifier(column))
        .collect();
    let unlisted: Vec<String> = model_columns
        .iter()
        .zip(&model_names)
        .filter(|(_, name)| !listed_names.contains(name))
        .map(|(column, _)| column.clone())
        .collect();
    let unknown: Vec<String> = listed_columns
        .iter()
        .zip(&listed_names)
        .filter(|(_, name)| !model_names.contains(name))
        .map(|(column, _)| column.clone())
        .collect();
    ScenarioExpectedColumns {
        listed: Some(listed_columns),
        unlisted,
        unknown,
    }
}
