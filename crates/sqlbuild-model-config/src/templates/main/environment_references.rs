//! The environment variables a template string names.

use crate::templates::_helpers::expressions::parse_expression;
use crate::templates::_helpers::pattern::template_spans;
use crate::templates::models::{Expression, TextPart};

const ENVIRONMENT_PREFIX: &str = "ENV:";

fn collect(expression: &Expression, names: &mut Vec<String>) {
    match expression {
        Expression::Text(_) => {}
        Expression::Reference(reference) => {
            if let Some(name) = reference.strip_prefix(ENVIRONMENT_PREFIX)
                && !names.iter().any(|known| known == name)
            {
                names.push(name.to_owned());
            }
        }
        Expression::Interpolated(parts) => {
            for part in parts {
                if let TextPart::Template { expression, .. } = part {
                    collect(expression, names);
                }
            }
        }
        Expression::Function { arguments, .. } => {
            for argument in arguments {
                collect(argument, names);
            }
        }
    }
}

/// Each `ENV:<name>` the templates in `text` name directly, in order and once each; an unparsable template
/// names none. A variable read through a var, as in `${wh}` where `wh = "${ENV:NAME}"`, is not listed.
#[must_use]
pub fn environment_references(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (start, end) in template_spans(text) {
        if let Ok(expression) = parse_expression(&text[start + 2..end - 1]) {
            collect(&expression, &mut names);
        }
    }
    names
}
