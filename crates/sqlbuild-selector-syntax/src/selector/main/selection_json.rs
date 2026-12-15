//! A selection as the web UI reads it.

use crate::selector::_helpers::json::quoted;
use crate::selector::main::selection_tokens::selection_tokens;
use crate::selector::models::{ParsedSelector, SelectionPart};

/// `text`'s tokens as JSON, with offsets in UTF-16 code units as JavaScript counts them. A token is
/// `{"start","end","parts"}`; a part is `{"start","end"}` with `"kind","value"`, `"path":[start,end]` or
/// `"error":{"code","message"}`, and `"upstream","downstream"` when it parsed.
pub fn selection_json(text: &str) -> String {
    let at = |byte: usize| text[..byte].encode_utf16().count();
    let tokens: Vec<String> = selection_tokens(text)
        .iter()
        .map(|token| {
            let parts: Vec<String> = token
                .parts
                .iter()
                .map(|part| {
                    format!(
                        "{{\"start\":{},\"end\":{},{}}}",
                        at(part.start),
                        at(part.end),
                        fields(part)
                    )
                })
                .collect();
            format!(
                "{{\"start\":{},\"end\":{},\"parts\":[{}]}}",
                at(token.start),
                at(token.end),
                parts.join(",")
            )
        })
        .collect();
    format!("[{}]", tokens.join(","))
}

fn fields(part: &SelectionPart) -> String {
    let expansion = |upstream: &bool, downstream: &bool| {
        format!("\"upstream\":{upstream},\"downstream\":{downstream}")
    };
    match &part.parsed {
        Ok(ParsedSelector::Kind {
            kind,
            value,
            upstream,
            downstream,
        }) => format!(
            "\"kind\":{},\"value\":{},{}",
            quoted(kind),
            quoted(value),
            expansion(upstream, downstream)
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
            expansion(upstream, downstream)
        ),
        Err(error) => format!(
            "\"error\":{{\"code\":{},\"message\":{}}}",
            quoted(error.code),
            quoted(&error.message)
        ),
    }
}
