//! Expand every `${...}` template in one string as text.

use crate::templates::_helpers::pattern::template_spans;
use crate::templates::_helpers::substitution::substituted;
use crate::templates::main::literal_template_text::literal_template_text;
use crate::templates::models::{TemplateFailure, TemplateOptions};
use crate::templates::types::TemplateHost;

/// Substitute every template in `text` as text, as `expand_template_string` does in Python.
pub fn expand_template_text<H: TemplateHost>(
    host: &H,
    text: &str,
    options: TemplateOptions,
) -> Result<String, TemplateFailure> {
    let expanded: String = substituted(host, text, &template_spans(text), options)?;
    Ok(match options.keep_literal_templates {
        true => expanded,
        false => literal_template_text(&expanded).into_owned(),
    })
}
