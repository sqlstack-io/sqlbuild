//! Register the snowflake functions and classes.

use crate::cost_telemetry::_helpers::snowflake::collect_snowflake_cost;
use crate::cost_telemetry::_helpers::snowflake::parse_sqlbuild_query_tag;
use crate::cost_telemetry::_helpers::snowflake::render_snowflake_query_history_sql;
use crate::cost_telemetry::_helpers::snowflake::snowflake_query_observations;
use crate::cost_telemetry::_helpers::snowflake::snowflake_statement_is_metadata_only;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the snowflake functions and classes.
pub fn register_snowflake(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            collect_snowflake_cost,
            snowflake_query_observations,
            render_snowflake_query_history_sql,
            snowflake_statement_is_metadata_only,
            parse_sqlbuild_query_tag
        ]
    );
    Ok(())
}
