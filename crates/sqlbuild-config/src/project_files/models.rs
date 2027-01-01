//! The project document joined with its configuration folder.

use crate::project_files::types::Origins;
use dagnet_discovery::models::ConfigValue;
use std::path::PathBuf;

/// Where a setting was written: a file relative to the project root and its one-based line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigOrigin {
    pub file: String,
    pub line: usize,
}

impl ConfigOrigin {
    /// The origin as `file:line`.
    pub fn label(&self) -> String {
        format!("{}:{}", self.file, self.line)
    }
}

/// The project document with the folder's sections joined in, and where each entry came from.
#[derive(Clone, Debug, PartialEq)]
pub struct CombinedProject {
    pub document: ConfigValue,
    pub origins: Origins,
    pub files: Vec<String>,
}

impl CombinedProject {
    /// Where the longest recorded prefix of `path` was written, if a folder file wrote it.
    pub fn origin_of(&self, path: &[&str]) -> Option<&ConfigOrigin> {
        let key: Vec<String> = path.iter().map(|part| (*part).to_owned()).collect();
        (1..=key.len())
            .rev()
            .find_map(|length| self.origins.get(&key[..length]))
    }
}

/// One file of a category, by its path relative to the project root and on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CategoryFile {
    pub(crate) category: &'static str,
    pub(crate) relative: String,
    pub(crate) path: PathBuf,
}
