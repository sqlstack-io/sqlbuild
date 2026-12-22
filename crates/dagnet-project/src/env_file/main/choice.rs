use crate::env_file::constants::DEFAULT_ENV_FILE;
use crate::env_file::models::{ChoiceSource, EnvFileChoice};

/// The path to read, relative to the project directory unless absolute; `""` turns loading off.
#[must_use]
pub fn choice(source: ChoiceSource, project_file: &str) -> EnvFileChoice {
    let configured: bool = source.text.is_some();
    let written: String = source.text.unwrap_or_else(|| DEFAULT_ENV_FILE.to_owned());
    let setting: String = match (&source.target, configured) {
        (Some(target), _) => format!("[targets.{target}] env_file in {project_file}"),
        (None, true) => format!("env_file in {project_file}"),
        (None, false) => format!("the default env_file = \"{DEFAULT_ENV_FILE}\""),
    };
    EnvFileChoice {
        path: (!written.is_empty()).then(|| source.project_dir.join(&written)),
        display: written,
        configured,
        setting,
    }
}
