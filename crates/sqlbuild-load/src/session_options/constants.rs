//! Names in the JSON Schema SQLLoad publishes for its sessions' options.

/// Where the schema keeps the definitions a kind's `$ref` names.
pub(crate) const DEFINITIONS_PREFIX: &str = "#/$defs/";
/// The extension that lists the loads an option applies to.
pub(crate) const APPLIES_TO: &str = "x-sqlload-applies-to";
