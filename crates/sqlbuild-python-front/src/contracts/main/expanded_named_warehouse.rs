//! The warehouse a resolved name maps to, with its `${...}` templates expanded.

use pyo3::prelude::{Bound, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyString};
use sqlbuild_config::command_connection::errors::CommandConnectionError;
use sqlbuild_config::command_connection::main::check_expanded_warehouse::check_expanded_warehouse;
use sqlbuild_config::command_connection::models::AuthoredWarehouse;
use sqlbuild_model_config::templates::models::TemplateOptions;

use crate::model_config::main::config::expanded_template_data::expanded_template_data;

/// `authored`'s warehouse with `${...}` templates expanded from `variables`; the inner error is C261 when the result is not a Snowflake warehouse identifier.
pub fn expanded_named_warehouse(
    authored: &AuthoredWarehouse,
    variables: &Bound<'_, PyDict>,
) -> PyResult<Result<String, CommandConnectionError>> {
    let py = variables.py();
    let expanded = expanded_template_data(
        PyString::new(py, &authored.warehouse).as_any(),
        (variables, &PyDict::new(py)),
        (
            TemplateOptions {
                allow_context: false,
                preserve_context_tokens: false,
                preserve_unknown_context: false,
                keep_literal_templates: false,
            },
            &authored.context_label(),
        ),
    )?;
    let warehouse: String = expanded.str()?.extract()?;
    Ok(check_expanded_warehouse(authored, &warehouse).map(|()| warehouse))
}
