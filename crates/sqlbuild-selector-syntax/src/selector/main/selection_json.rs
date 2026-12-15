//! A selection as the web UI reads it.

use crate::selector::_helpers::json::quoted;
use crate::selector::_helpers::tokens::selection_tokens;
use crate::selector::models::{ParsedSelector, SelectionPart, SelectionToken};

/// `text`'s tokens as JSON, with offsets in the UTF-16 code units JavaScript counts.
pub fn selection_json(text: &str) -> String {
    let tokens: Vec<String> = selection_tokens(text)
        .iter()
        .map(|token| token_json(text, token))
        .collect();
    format!("[{}]", tokens.join(","))
}

fn token_json(text: &str, token: &SelectionToken) -> String {
    let parts: Vec<String> = token
        .parts
        .iter()
        .map(|part| part_json(text, part))
        .collect();
    format!(
        "{{\"start\":{},\"end\":{},\"parts\":[{}]}}",
        utf16_offset(text, token.start),
        utf16_offset(text, token.end),
        parts.join(",")
    )
}

/// A part's offsets, then `kind` and `value`, `path`, or `error`; `upstream` and `downstream` when it parsed.
fn part_json(text: &str, part: &SelectionPart) -> String {
    let fields: String = match &part.parsed {
        Ok(ParsedSelector::Kind {
            kind,
            value,
            upstream,
            downstream,
        }) => format!(
            "\"kind\":{},\"value\":{},{}",
            quoted(kind),
            quoted(value),
            expansion(*upstream, *downstream)
        ),
        Ok(ParsedSelector::Path {
            start,
            end,
            upstream,
            downstream,
        }) => format!(
            "\"path\":[{},{}],{}",
            quoted(start),
            quoted(end),
            expansion(*upstream, *downstream)
        ),
        Err(error) => format!(
            "\"error\":{{\"code\":{},\"message\":{}}}",
            quoted(error.code),
            quoted(&error.message)
        ),
    };
    format!(
        "{{\"start\":{},\"end\":{},{fields}}}",
        utf16_offset(text, part.start),
        utf16_offset(text, part.end)
    )
}

fn expansion(upstream: bool, downstream: bool) -> String {
    format!("\"upstream\":{upstream},\"downstream\":{downstream}")
}

fn utf16_offset(text: &str, byte: usize) -> usize {
    text[..byte].encode_utf16().count()
}
