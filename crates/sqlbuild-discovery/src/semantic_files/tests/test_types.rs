use crate::semantic_files::models::SemanticFiles;

pub(super) struct SemanticFilesTestCase {
    pub(super) description: &'static str,
    pub(super) files: &'static [(&'static str, &'static str)],
    pub(super) extra_paths: &'static [&'static str],
    pub(super) expected_files: SemanticFiles,
}

pub(super) struct SemanticFailureTestCase {
    pub(super) description: &'static str,
    pub(super) files: &'static [(&'static str, &'static str)],
    pub(super) expected_message: &'static str,
    pub(super) expected_help: Option<&'static str>,
}
