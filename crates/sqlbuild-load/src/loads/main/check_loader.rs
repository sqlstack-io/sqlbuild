//! Check a `@loader`'s options as SQLLoad reads a Python table's, without connecting anywhere.

use sqlload::python_sources::models::PythonSource;

use crate::loads::_helpers::loaders::{
    loader_problem, python_source, refused_connection, refused_option, renamed_table,
    table_settings,
};
use crate::loads::_helpers::project::{check_project, project_problem};
use crate::loads::models::{LoadCheck, LoadProblem, LoaderDeclaration};

/// `loader`'s table settings as SQLLoad reads them, with the columns SQLBuild gives it, or why they can't be used.
pub fn check_loader(
    check: &LoadCheck,
    loader: &LoaderDeclaration,
) -> Result<toml::Table, LoadProblem> {
    refused_option(loader)?;
    refused_connection(check, loader)?;
    renamed_table(check, loader)?;
    let table: toml::Table = table_settings(loader, check.warehouse);
    let source: PythonSource = python_source(loader, &table)?;
    let (text, sessions) = check_project(check, None).map_err(|message| LoadProblem {
        message,
        path: Vec::new(),
    })?;
    project_problem(check, &text, (&[source], sessions))
        .map_or(Ok(table), |message| Err(loader_problem(loader, &message)))
}
