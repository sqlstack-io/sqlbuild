/// The field of SQLLoad's exported connection schema that tags each key of a shared warehouse connection with the tool that reads it.
pub(crate) const CONNECTION_KEYS_FIELD: &str = "x-connection-keys";

/// The key that names where a target builds; it belongs on the target, not on its connection.
pub(crate) const TARGET_SCHEMA_KEY: &str = "schema";
