//! Point a project-file rejection at the configuration folder file that wrote the setting.

use crate::project::errors::{ConfigFailure, MessagePiece};
use crate::project::models::ConfigFile;
use crate::project_files::constants::FOLDER_NOTE;
use crate::project_files::models::CombinedProject;

/// The key path a rejection message starts by naming, such as `targets.dev` or `path_defaults['marts'].tags`.
fn leading_key(text: &str) -> Vec<String> {
    let token: &str = text.split_whitespace().next().unwrap_or_default();
    let token: &str = token
        .trim_start_matches('[')
        .trim_end_matches([']', ':', ',', ';']);
    token
        .replace("['", ".")
        .replace("[\"", ".")
        .replace("']", "")
        .replace("\"]", "")
        .split('.')
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `failure`, led by the folder file and line that wrote the setting it names; a setting of a folder section whose file is unknown names the project file or its config folder.
pub fn placed_failure(project: &CombinedProject, failure: ConfigFailure) -> ConfigFailure {
    if project.files.is_empty() {
        return failure;
    }
    let [
        MessagePiece::File(ConfigFile::Project),
        MessagePiece::Text(text),
        ..,
    ] = failure.message.as_slice()
    else {
        return failure;
    };
    let key: Vec<String> = leading_key(text);
    let path: Vec<&str> = key.iter().map(String::as_str).collect();
    let lead: Vec<MessagePiece> = match project.origin_of(&path) {
        Some(origin) => vec![MessagePiece::Text(origin.label())],
        None if project
            .origins
            .keys()
            .any(|written| written.first() == key.first()) =>
        {
            vec![
                MessagePiece::File(ConfigFile::Project),
                MessagePiece::Text(FOLDER_NOTE.to_owned()),
            ]
        }
        None => return failure,
    };
    let mut message: Vec<MessagePiece> = lead;
    message.extend(failure.message.into_iter().skip(1));
    ConfigFailure { message, ..failure }
}
