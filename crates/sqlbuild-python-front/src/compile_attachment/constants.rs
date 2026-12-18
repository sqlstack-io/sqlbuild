//! Keys of a project variable declaration that the shared vars resolution reads.

/// Marks a declaration whose types are read but never refused, as the `--changed` base compile's are.
pub const UNCHECKED_DECLARATION: &str = "unchecked";

/// Where a `${...}` template starts in a raw variable value.
pub(crate) const TEMPLATE_OPEN: &str = "${";
