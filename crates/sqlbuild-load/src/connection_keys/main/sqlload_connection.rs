//! A target's warehouse connection as SQLLoad's connection, for SQLLoad to open itself: only the keys both tools read, checked by SQLLoad.

use sqlload::project::constants::SQLBUILD_OWNER;
use sqlload::project::models::ConnectionConfig;

use crate::connection_keys::_helpers::key_owner::key_owners;
use crate::source_connections::main::source_connections::source_connections;
use sqlbuild_config::effective::constants::CONNECTION_KIND_KEY;

/// The connection `name` with `settings` as SQLLoad's connection, without the keys only SQLBuild reads, or SQLLoad's message naming what it can't use, such as a sign-in or a key it can't use yet.
pub fn sqlload_connection(name: &str, settings: toml::Table) -> Result<ConnectionConfig, String> {
    let kind: String = settings
        .get(CONNECTION_KIND_KEY)
        .and_then(toml::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let owners = key_owners(&kind).unwrap_or_default();
    let shared: toml::Table = settings
        .into_iter()
        .filter(|(key, _)| owners.get(key).and_then(|owner| owner.as_str()) != Some(SQLBUILD_OWNER))
        .collect();
    let mut connections = toml::Table::new();
    connections.insert(name.to_owned(), toml::Value::Table(shared));
    let mut parsed = source_connections(connections)?;
    parsed
        .remove(name)
        .ok_or_else(|| format!("SQLLoad read no connection {name}"))
}
