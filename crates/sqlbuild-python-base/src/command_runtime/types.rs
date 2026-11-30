//! The running command's record of its adapters' database path keys.

use std::collections::BTreeMap;

/// Each resolved adapter's `local_database_path_key`, by project directory and adapter name.
pub type CommandPathKeys = BTreeMap<(String, String), Option<String>>;
