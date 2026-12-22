//! Read `--config` once before any store opens; the replaced flags fail with where their settings went.

use dagnet_store::store::errors::ControlError;

use crate::server_config::constants::REPLACED_SERVER_FLAGS;
use crate::server_config::models::ServerConfig;
use dagnet_commands::argv::models::{Namespace, Value};

pub(crate) fn read_server_config(namespace: &Namespace) -> Result<ServerConfig, ControlError> {
    if let Some((_, flag, section)) = REPLACED_SERVER_FLAGS
        .iter()
        .find(|(destination, _, _)| text(namespace, destination).is_some())
    {
        return Err(ControlError::Invalid(format!(
            "{flag} was replaced by --config: put its settings in the {section} section of \
             server.toml and start the server with --config <path>"
        )));
    }
    let Some(path) = text(namespace, "control_config") else {
        return Ok(ServerConfig::default());
    };
    dagnet_cli::server_config::main::read_server_config::read_server_config(&path)
        .map_err(ControlError::Invalid)
}

fn text(namespace: &Namespace, name: &str) -> Option<String> {
    match namespace.get(name) {
        Some(Value::Str(text) | Value::Path(text)) => Some(text.clone()),
        _ => None,
    }
}
