use crate::selector::constants::INTERSECTION_SEPARATOR;
use crate::selector::main::parse_selector::parse_selector;
use crate::selector::main::token_spans::token_spans;
use crate::selector::models::{SelectionPart, SelectionToken};

/// `text`'s whitespace-separated tokens and their comma parts, each parsed, as a `-s` selection reads them.
pub(crate) fn selection_tokens(text: &str) -> Vec<SelectionToken> {
    token_spans(text)
        .into_iter()
        .map(|(start, end, _)| token(text, start, end))
        .collect()
}

fn token(text: &str, start: usize, end: usize) -> SelectionToken {
    let mut parts: Vec<SelectionPart> = Vec::new();
    let mut from: usize = start;
    for raw in text[start..end].split(INTERSECTION_SEPARATOR) {
        parts.push(SelectionPart {
            start: from,
            end: from + raw.len(),
            parsed: parse_selector(raw),
        });
        from += raw.len() + INTERSECTION_SEPARATOR.len_utf8();
    }
    SelectionToken { start, end, parts }
}
