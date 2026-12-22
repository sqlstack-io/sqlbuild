use crate::env_file::_helpers::read::{read_pairs, shared_read_warning};
use crate::env_file::errors::EnvFileError;
use crate::env_file::models::EnvFileChoice;
use crate::env_file::types::ChosenPairs;

/// The file's pairs and its permissions warning; `None` pairs when loading is off or an unconfigured file is absent.
pub fn chosen_pairs(choice: &EnvFileChoice) -> Result<ChosenPairs, EnvFileError> {
    let Some(path) = &choice.path else {
        return Ok((None, None));
    };
    match read_pairs(path, choice)? {
        Some(pairs) => Ok((Some(pairs), shared_read_warning(path, choice))),
        None if choice.configured => Err(EnvFileError::Missing {
            choice: choice.clone(),
        }),
        None => Ok((None, None)),
    }
}
