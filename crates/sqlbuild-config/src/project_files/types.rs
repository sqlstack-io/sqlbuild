//! Shapes the configuration folder's joining shares.

use crate::project_files::models::ConfigOrigin;
use dagnet_discovery::models::ConfigValue;
use std::collections::HashMap;

/// Each key path, such as `["targets", "prod"]`, and where it was written.
pub type Origins = HashMap<Vec<String>, ConfigOrigin>;
/// Each folder file's text, by its path relative to the project root.
pub type FolderTexts = HashMap<String, String>;
/// One joined section's name and entries.
pub(crate) type Section = (String, Vec<(ConfigValue, ConfigValue)>);
