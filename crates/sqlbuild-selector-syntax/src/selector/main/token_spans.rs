//! Where a selection's tokens sit in its text.

/// Each whitespace-separated token of `text` with its byte range, as `sqb` splits a selection.
pub fn token_spans(text: &str) -> Vec<(usize, usize, &str)> {
    let mut spans: Vec<(usize, usize, &str)> = Vec::new();
    let mut start: Option<usize> = None;
    for (index, character) in text.char_indices().chain([(text.len(), ' ')]) {
        match (start, character.is_whitespace()) {
            (None, false) => start = Some(index),
            (Some(begin), true) => {
                spans.push((begin, index, &text[begin..index]));
                start = None;
            }
            _ => {}
        }
    }
    spans
}
