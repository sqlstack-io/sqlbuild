//! The rules a walk of a project's files uses: the folders project reuse leaves out and the files counted by presence only.

use crate::digest::constants::{
    EXCLUDED_DIRECTORIES, EXCLUDED_ROOT_DIRECTORIES, PRESENCE_ONLY_FILE_SUFFIXES,
};
use crate::project_snapshot::models::SnapshotRules;

/// The project walk's rules, with `output_files` as the files holding this command's output.
#[must_use]
pub fn project_snapshot_rules(output_files: Vec<(u64, u64)>) -> SnapshotRules {
    SnapshotRules {
        excluded: EXCLUDED_DIRECTORIES
            .iter()
            .map(ToString::to_string)
            .collect(),
        excluded_root: EXCLUDED_ROOT_DIRECTORIES
            .iter()
            .map(ToString::to_string)
            .collect(),
        presence_suffixes: PRESENCE_ONLY_FILE_SUFFIXES
            .iter()
            .map(ToString::to_string)
            .collect(),
        output_files,
    }
}
