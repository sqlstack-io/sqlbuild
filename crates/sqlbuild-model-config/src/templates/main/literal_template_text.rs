//! A final value's `$${...}` written as the literal `${...}`.

use std::borrow::Cow;

use crate::templates::constants::{LITERAL_TEMPLATE_OPEN, TEMPLATE_OPEN};

/// `text` with each `$${` that kept a template literal through expansion written as `${`.
pub fn literal_template_text(text: &str) -> Cow<'_, str> {
    if text.contains(LITERAL_TEMPLATE_OPEN) {
        Cow::Owned(text.replace(LITERAL_TEMPLATE_OPEN, TEMPLATE_OPEN))
    } else {
        Cow::Borrowed(text)
    }
}
