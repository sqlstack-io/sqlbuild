//! The environment variables a template string names.

use crate::templates::_helpers::evaluation::ENVIRONMENT_NAMESPACE;
use crate::templates::_helpers::expressions::parse_expression;
use crate::templates::_helpers::pattern::template_spans;
use crate::templates::models::{Expression, TextPart};

fn collect(expression: &Expression, mut names: Vec<String>) -> Vec<String> {
    match expression {
        Expression::Text(_) => {}
        Expression::Reference(reference) => {
            if let Some((ENVIRONMENT_NAMESPACE, name)) = reference.split_once(':')
                && !names.iter().any(|known| known == name)
            {
                names.push(name.to_owned());
            }
        }
        Expression::Interpolated(parts) => {
            for part in parts {
                if let TextPart::Template { expression, .. } = part {
                    names = collect(expression, names);
                }
            }
        }
        Expression::Function { arguments, .. } => {
            for argument in arguments {
                names = collect(argument, names);
            }
        }
    }
    names
}

/// Each `ENV:<name>` the templates in `text` name directly, once each; not one read through a var.
#[must_use]
pub fn environment_references(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (start, end) in template_spans(text) {
        if let Ok(expression) = parse_expression(&text[start + 2..end - 1]) {
            names = collect(&expression, names);
        }
    }
    names
}
