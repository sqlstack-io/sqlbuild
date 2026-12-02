//! `sqb scenario test` flag combinations rejected before any scenario runs.

use crate::scenario_command::constants::LOCAL_RETAIN_UNSUPPORTED_CODE;
use crate::scenario_command::errors::ScenarioCommandError;
use crate::scenario_command::models::ScenarioTestFlags;

/// `--run-on local` cannot retain: its DuckDB files are always kept.
pub fn validate_scenario_test_flags(flags: ScenarioTestFlags) -> Result<(), ScenarioCommandError> {
    if flags.local && flags.retain {
        return Err(ScenarioCommandError {
            code: LOCAL_RETAIN_UNSUPPORTED_CODE,
            message: "scenario test --run-on local does not support --retain".to_owned(),
            help: Some(
                "Local scenario DuckDB files are always kept under target/run/scenarios/."
                    .to_owned(),
            ),
        });
    }
    Ok(())
}
