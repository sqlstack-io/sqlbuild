//! What an edit did to a model header.

use std::collections::BTreeSet;

use sqlbuild_core::full_compile::models::FullCompile;

/// What an edit did to one model's header.
#[derive(Debug, PartialEq, Eq)]
pub enum HeaderChange {
    /// The header's keys and values are unchanged.
    Unchanged,
    /// The header is unchanged but discovery must resolve new inputs.
    ReferencesChanged,
    /// These keys changed, every one of which the delta recompiles.
    Patched(BTreeSet<String>),
    /// Why the delta cannot recompile this header change.
    Unsupported(FullCompile),
    /// The file does not parse; the delta reports its error as a full compile would.
    Unparsed,
}
