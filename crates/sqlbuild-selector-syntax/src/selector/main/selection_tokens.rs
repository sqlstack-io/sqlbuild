//! A whole selection, split as `sqb` splits it.

use crate::selector::constants::INTERSECTION_SEPARATOR;
use crate::selector::main::parse_selector::parse_selector;
use crate::selector::models::{SelectionPart, SelectionToken};

/// The tokens of `text` as `sqb build -s` reads them: whitespace separates tokens and commas separate a token's
/// parts, each parsed on its own.
pub fn selection_tokens(text: &str) -> Vec<SelectionToken> {
    let mut tokens: Vec<SelectionToken> = Vec::new();
    let mut start: Option<usize> = None;
    for (index, character) in text.char_indices().chain([(text.len(), ' ')]) {
        match (start, character.is_whitespace()) {
            (None, false) => start = Some(index),
            (Some(from), true) => {
                tokens.push(token(text, from, index));
                start = None;
            }
            _ => {}
        }
    }
    tokens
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
