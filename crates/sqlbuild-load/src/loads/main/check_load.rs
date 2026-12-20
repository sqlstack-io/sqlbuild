//! Check a load as SQLLoad reads it, with the column types of the sources it fills, without connecting anywhere.

use crate::loads::_helpers::problems::problem;
use crate::loads::_helpers::project::{check_project, project_problem};
use crate::loads::_helpers::settings::{at, refuse_warehouse_connection, with_source_columns};
use crate::loads::models::{LoadCheck, LoadDeclaration, LoadProblem};

/// `load`'s settings with its sources' column types, as SQLLoad reads them, or why it can't be used.
pub fn check_load(check: &LoadCheck, load: &LoadDeclaration) -> Result<toml::Table, LoadProblem> {
    refuse_warehouse_connection(check, load)?;
    let settings: toml::Table = with_source_columns(load, check.warehouse)?;
    let (text, sessions) = check_project(check, Some((&load.name, settings.clone())))
        .map_err(|message| at(&[], message))?;
    project_problem(check, &text, (&[], sessions))
        .map_or(Ok(settings), |message| Err(problem(&load.name, &message)))
}
