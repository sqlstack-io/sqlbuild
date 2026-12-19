//! The tool that reads a key of a shared warehouse connection, read from the schema the pinned SQLLoad publishes, so no list of keys is kept here.

use serde_json::Value;
use sqlload::project::main::config_schema::config_schema;

use crate::connection_keys::constants::CONNECTION_KEYS_FIELD;

/// The tags of every key a `kind` connection takes, `None` for a kind SQLBuild and SQLLoad don't share.
pub(crate) fn key_owners(kind: &str) -> Option<serde_json::Map<String, Value>> {
    config_schema()[CONNECTION_KEYS_FIELD][kind]
        .as_object()
        .cloned()
}
