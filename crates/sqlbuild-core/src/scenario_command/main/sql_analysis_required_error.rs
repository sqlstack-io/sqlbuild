//! The error when a local scenario run needs SQL analysis that is turned off.

use crate::scenario_command::constants::SQL_VALIDATION_REQUIRED_CODE;
use crate::scenario_command::errors::ScenarioCommandError;

/// Turned off by `--no-sql-analysis`, or by the config file `guidance` names as `(note, help)`.
#[must_use]
pub fn sql_analysis_required_error(
    disabled_by_flag: bool,
    guidance: Option<(String, String)>,
) -> Option<ScenarioCommandError> {
    let subject: &str = "scenario test --run-on local";
    if disabled_by_flag {
        return Some(ScenarioCommandError {
            code: SQL_VALIDATION_REQUIRED_CODE,
            message: format!(
                "{subject} requires SQL analysis, but `--no-sql-analysis` turns it off"
            ),
            help: Some("run the command without `--no-sql-analysis`".to_owned()),
        });
    }
    let (note, help) = guidance?;
    Some(ScenarioCommandError {
        code: SQL_VALIDATION_REQUIRED_CODE,
        message: format!("{subject} requires SQL analysis; {note}"),
        help: Some(help),
    })
}
