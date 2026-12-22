use crate::argv::main::text::text;
use crate::argv::models::Namespace;
use crate::server_config::constants::CONTROL_URL_FILE_SUFFIX;
use crate::server_config::main::control_url_file::control_url_file;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use std::path::PathBuf;

/// The control database URL: `variable`, or the file `variable` with `_FILE` names, which is read again when the database rejects the server's login; the project's SQLite store without either. Setting both is an error.
pub fn control_database(
    namespace: &Namespace,
    variable: &str,
    local_path: &str,
) -> Result<String, ControlError> {
    let file_variable = format!("{variable}{CONTROL_URL_FILE_SUFFIX}");
    match (
        std::env::var_os(variable).is_some(),
        control_url_file(variable),
    ) {
        (true, Some(_)) => {
            return Err(ControlError::Invalid(format!(
                "both {variable} and {file_variable} are set; set only one of them"
            )));
        }
        (false, Some(path)) => return ControlStore::read_url_file(&path),
        (_, None) => {}
    }
    match std::env::var(variable) {
        Ok(value) => Ok(value),
        Err(std::env::VarError::NotPresent) => Ok(PathBuf::from(
            text(namespace, "project_dir").unwrap_or_else(|| ".".into()),
        )
        .join(local_path)
        .to_string_lossy()
        .into_owned()),
        Err(std::env::VarError::NotUnicode(_)) => Err(ControlError::Invalid(
            "control database variable must be UTF-8".into(),
        )),
    }
}
