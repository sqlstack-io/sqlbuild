//! Where a semantic block's errors are reported, and the text values it reads.

use dagnet_core::text::main::python_strip::python_strip;

use crate::errors::ConfigError;
use crate::semantic_layer::constants::SEMANTIC_LABEL;
use crate::types::AuthoredNode;

/// The model file a semantic block is read from, which its errors name.
#[derive(Clone, Copy)]
pub(crate) struct Site<'a> {
    pub(crate) path: &'a str,
}

impl Site<'_> {
    /// The `CompileInputError` `<path> model semantic <text>`.
    pub(crate) fn error(&self, text: &str) -> ConfigError {
        ConfigError::compile(format!("{} {SEMANTIC_LABEL} {text}", self.path))
    }
}

/// The text of a string whose `strip()` Python finds non-empty, `None` otherwise.
pub(crate) fn non_blank_text<N: AuthoredNode>(node: &N) -> Option<String> {
    node.text().filter(|text| !python_strip(text).is_empty())
}
