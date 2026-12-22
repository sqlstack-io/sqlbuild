//! Read `--config` once before any store opens.

use dagnet_store::store::errors::ControlError;

use crate::argv::main::text::text;
use crate::argv::models::Namespace;
use crate::server_config::models::ServerConfig;

pub fn read_server_config(namespace: &Namespace) -> Result<ServerConfig, ControlError> {
    let Some(path) = text(namespace, "control_config") else {
        return Ok(ServerConfig::default());
    };
    dagnet_cli::server_config::main::read_server_config::read_server_config(&path)
        .map_err(ControlError::Invalid)
}
