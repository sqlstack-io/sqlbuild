//! Names in the JSON Schema SQLLoad publishes for its sessions' options.

/// Where the schema keeps the definitions a kind's `$ref` names.
pub(crate) const DEFINITIONS_PREFIX: &str = "#/$defs/";
/// The extension that lists the loads an option applies to.
pub(crate) const APPLIES_TO: &str = "x-sqlload-applies-to";
/// The connection key that chooses how SQLLoad's session loads, on the warehouses whose session takes it.
pub(crate) const LOAD_METHOD_KEY: &str = "load_method";
/// The loads SQLBuild runs through a session: a `load:`'s sources and a `@loader`'s Python tables.
pub(crate) const SESSION_LOADS: [&str; 2] = ["sources", "python_tables"];
