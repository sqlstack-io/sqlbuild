//! Why a target's warehouse connection sets a key SQLBuild can't use: one no warehouse client takes, or one only SQLLoad uses yet.

use sqlbuild_config::command_connection::constants::{DUCKDB_ADAPTER, SNOWFLAKE_LIKE_KEYS};
use sqlbuild_config::effective::constants::CONNECTION_KIND_KEY;
use sqlload::project::constants::{NOT_YET_IN_SQLBUILD_OWNER, RENAMED_CONNECTION_KEYS};

use crate::connection_keys::_helpers::key_owner::key_owners;
use crate::connection_keys::constants::TARGET_SCHEMA_KEY;

/// The first of `keys` a `kind` target connection can't set, and why, or `None` when SQLBuild reads them all; any keys pass for a kind SQLLoad doesn't share. A key SQLLoad can't use yet passes: loads write through SQLBuild's own session.
pub fn connection_key_problem(kind: &str, keys: &[&str]) -> Option<String> {
    let owners = key_owners(kind)?;
    keys.iter()
        .filter(|key| **key != CONNECTION_KIND_KEY)
        .find_map(|key| match owners.get(*key).and_then(|owner| owner.as_str()) {
            None if *key == TARGET_SCHEMA_KEY => Some(format!(
                "{key} isn't a {kind} connection key; set {key} on the target"
            )),
            None if kind == DUCKDB_ADAPTER && SNOWFLAKE_LIKE_KEYS.contains(key) => Some(format!(
                "{key} isn't a {kind} connection key but a Snowflake one; if this is a Snowflake local config, add `adapter = \"snowflake\"` at the top of sqlbuild_local.toml, before any section"
            )),
            None => Some(changed_key(kind, key).unwrap_or_else(|| format!(
                "{key} isn't a {kind} connection key; check its spelling against the {kind} adapter's connection settings"
            ))),
            Some(NOT_YET_IN_SQLBUILD_OWNER) => Some(format!(
                "{key} is a {kind} connection key only SQLLoad's own projects can use yet, not SQLBuild's targets"
            )),
            Some(_) => None,
        })
}

/// The key SQLLoad renamed `key` to on a `kind` connection, said as SQLLoad says it.
fn changed_key(kind: &str, key: &str) -> Option<String> {
    RENAMED_CONNECTION_KEYS
        .iter()
        .find(|(renamed_kind, old, _)| *renamed_kind == kind && *old == key)
        .map(|(_, old, new)| format!("{old} was renamed {new}; write {new} = ..."))
}
