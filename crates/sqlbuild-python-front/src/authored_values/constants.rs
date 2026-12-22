//! Limits the authored-value renderers share.

/// The most digits a warehouse decimal holds; a longer plain float keeps its exponent form.
pub(crate) const MAX_DECIMAL_DIGITS: usize = 38;
