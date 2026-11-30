//! The error when an adapter has no SQL analysis dialect for local scenario runs.

use crate::scenario_command::constants::LOCAL_DIALECT_REQUIRED_CODE;
use crate::scenario_command::errors::ScenarioCommandError;

/// A local run converts scenario SQL from the adapter's SQL analysis dialect.
#[must_use]
pub fn local_dialect_required_error(adapter_name: &str) -> ScenarioCommandError {
    ScenarioCommandError {
        code: LOCAL_DIALECT_REQUIRED_CODE,
        message: format!(
            "Adapter '{adapter_name}' must define a SQL analysis dialect to run scenarios locally"
        ),
        help: Some(
            "Set sql_analysis_dialect_name on the adapter, or run the scenarios with \
             --run-on warehouse."
                .to_owned(),
        ),
    }
}
