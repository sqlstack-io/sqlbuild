//! Open the output store `server.toml` names, or the default folder for the control store.

use crate::run_output::_helpers::store::folders::{default_folder, user_folders};
use crate::run_output::models::OutputSettings;
use dagnet_server::run_output::constants::FILE_SCHEME;
use dagnet_server::run_output::models::OutputStore;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
/// A local folder is created when missing; an S3 store takes its credentials from the standard AWS environment or role.
pub fn open_output_store(
    settings: &OutputSettings,
    control: &ControlStore,
) -> Result<OutputStore, ControlError> {
    let location: String = match &settings.store {
        Some(location) => location.clone(),
        None => format!(
            "{FILE_SCHEME}{}",
            default_folder(control, user_folders())?.display()
        ),
    };
    dagnet_server::run_output::main::open_output_store::open_output_store(
        location,
        settings.max_bytes_per_run,
    )
}
