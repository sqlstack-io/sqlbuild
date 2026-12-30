//! Expand the `${...}` templates in one string exactly as the Python template resolver does.

use std::borrow::Cow;

use crate::templates::_helpers::evaluation::evaluate;
use crate::templates::_helpers::expressions::parse_expression;
use crate::templates::_helpers::pattern::template_spans;
use crate::templates::_helpers::substitution::substituted;
use crate::templates::main::literal_template_text::literal_template_text;
use crate::templates::models::{StringExpansion, TemplateFailure, TemplateOptions};
use crate::templates::types::TemplateHost;

/// Expand `text`: a whole-string template keeps its value, others are substituted as text.
pub fn expand_template_string<H: TemplateHost>(
    host: &H,
    text: &str,
    options: TemplateOptions,
) -> Result<StringExpansion<H::Value>, TemplateFailure> {
    let spans: Vec<(usize, usize)> = template_spans(text);
    if let [(start, end)] = spans.as_slice()
        && *start == 0
        && *end == text.len()
    {
        let expression = parse_expression(&text[2..text.len() - 1])?;
        return evaluate(host, &expression, options).map(StringExpansion::Value);
    }
    let expanded: Cow<'_, str> = if spans.is_empty() {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(substituted(host, text, &spans, options)?)
    };
    let literal: Option<String> = match options.keep_literal_templates {
        true => None,
        false => match literal_template_text(&expanded) {
            Cow::Owned(literal) => Some(literal),
            Cow::Borrowed(_) => None,
        },
    };
    Ok(match (literal, expanded) {
        (Some(result), _) | (None, Cow::Owned(result)) => StringExpansion::Text(result),
        (None, Cow::Borrowed(_)) => StringExpansion::Unchanged,
    })
}
