//! Lead a configuration refusal with the file and line that wrote the key it rejects.

use crate::project::errors::{ConfigFailure, FailureClass, MessagePiece};
use crate::project::models::ConfigFile;
use crate::project_files::_helpers::spans::key_path_line;
use crate::project_files::models::CombinedProject;

/// `failure` of `file`, led by `file:line` of the key it rejects: the folder file that wrote that key, or else `file`.
pub fn placed_failure(
    project: &CombinedProject,
    file: ConfigFile,
    failure: ConfigFailure,
) -> ConfigFailure {
    if failure.class != FailureClass::ProjectConfig {
        return failure;
    }
    let key: Vec<&str> = failure.key.iter().map(String::as_str).collect();
    let (lead, line): (MessagePiece, usize) = match project.origin_of(&key) {
        Some(origin) => {
            let written = project
                .folder_texts
                .get(&origin.file)
                .and_then(|text| key_path_line(text, &failure.key));
            (
                MessagePiece::Text(origin.file.clone()),
                written.unwrap_or(origin.line),
            )
        }
        None => (
            MessagePiece::File(file),
            key_path_line(&project.text, &failure.key).unwrap_or(1),
        ),
    };
    let mut rest: Vec<MessagePiece> = failure.message;
    if rest.first() == Some(&MessagePiece::File(file)) {
        rest.remove(0);
    }
    match rest.first_mut() {
        Some(MessagePiece::Text(text)) => {
            *text = format!(":{line} {}", text.strip_prefix(' ').unwrap_or(text));
        }
        _ => rest.insert(0, MessagePiece::Text(format!(":{line} "))),
    }
    rest.insert(0, lead);
    ConfigFailure {
        message: rest,
        ..failure
    }
}
