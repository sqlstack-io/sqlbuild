//! One dbt node row and its messages, rendered from a Python `DbtNodeExecutionResult`.

use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_core::cli_text::models::CliStyle;
use sqlbuild_core::dbt_events::main::render_dbt_node_row::render_dbt_node_row;
use sqlbuild_core::dbt_events::models::DbtRowPosition;

use crate::dbt_events::_helpers::results::native_result;

/// One dbt node row and its messages.
pub fn render_dbt_node_result(
    result: &Bound<'_, PyAny>,
    position: DbtRowPosition,
    detail: Option<String>,
    use_color: bool,
) -> PyResult<String> {
    Ok(render_dbt_node_row(
        &native_result(result)?,
        position,
        &detail.unwrap_or_default(),
        CliStyle { use_color },
    ))
}
