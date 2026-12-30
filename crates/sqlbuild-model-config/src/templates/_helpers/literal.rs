//! How `$${...}` reads in authored text and in the values templates write into it.

use std::borrow::Cow;

use crate::templates::constants::{LITERAL_TEMPLATE_OPEN, TEMPLATE_OPEN};
use crate::templates::main::literal_template_text::literal_template_text;
use crate::templates::models::TemplateOptions;

/// Authored `text` as this pass leaves it: kept as written for a later pass, else each `$${` written as `${`.
pub(crate) fn authored_text(text: &str, options: TemplateOptions) -> Cow<'_, str> {
    match options.keep_literal_templates {
        true => Cow::Borrowed(text),
        false => literal_template_text(text),
    }
}

/// A value's final text as this pass writes it: a pass that keeps literal templates writes each `${` as `$${`, so no later pass expands it and the final pass gives back the same text.
pub(crate) fn value_text(text: &str, options: TemplateOptions) -> Cow<'_, str> {
    match options.keep_literal_templates {
        true => kept_value_text(text),
        false => Cow::Borrowed(text),
    }
}

/// `text` with each `${` written as `$${`.
pub(crate) fn kept_value_text(text: &str) -> Cow<'_, str> {
    if text.contains(TEMPLATE_OPEN) {
        Cow::Owned(text.replace(TEMPLATE_OPEN, LITERAL_TEMPLATE_OPEN))
    } else {
        Cow::Borrowed(text)
    }
}
