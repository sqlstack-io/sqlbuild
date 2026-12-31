//! Shapes the configuration folder's joining shares.

use crate::project_files::models::ConfigOrigin;
use dagnet_discovery::models::ConfigValue;

/// Each key path, such as `["targets", "prod"]`, and where it was written.
pub type Origins = Vec<(Vec<String>, ConfigOrigin)>;
/// One joined section's name and entries.
pub(crate) type Section = (String, Vec<(ConfigValue, ConfigValue)>);
