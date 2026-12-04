//! The Python exceptions command connection failures are raised as.

use pyo3::prelude::{PyErr, Python};
use sqlbuild_config::command_connection::errors::CommandConnectionError;
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::types::ErrorId;

/// The `CliUserError` or `ProjectConfigError` for `error`.
pub fn raised_connection_error(py: Python<'_>, error: CommandConnectionError) -> PyErr {
    match error {
        CommandConnectionError::User {
            code,
            message,
            help,
        } => new_error(py, ErrorId::CliUser, &message, (code, help.as_deref())),
        CommandConnectionError::ProjectConfig(message) => {
            new_error(py, ErrorId::ProjectConfig, &message, (None, None))
        }
    }
}
