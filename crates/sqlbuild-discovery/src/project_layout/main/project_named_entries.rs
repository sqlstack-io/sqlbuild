//! `project_named_entries`: the top-level entries the project's own settings and runs account for.

use std::path::Path;

use crate::project_layout::_helpers::named::{
    config_folder_entries, env_file_entries, written_entries,
};

/// The top-level entries of `root` that hold written output, named env files or the config folder.
#[must_use]
pub fn project_named_entries(root: &Path) -> Vec<String> {
    [
        written_entries(root),
        env_file_entries(root),
        config_folder_entries(root),
    ]
    .concat()
}
