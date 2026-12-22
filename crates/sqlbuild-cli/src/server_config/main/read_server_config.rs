//! Read `--config` once before any store opens.

use dagnet_store::store::errors::ControlError;

use crate::argv::models::{Namespace, Value};
use crate::server_config::models::ServerConfig;

pub(crate) fn read_server_config(namespace: &Namespace) -> Result<ServerConfig, ControlError> {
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
