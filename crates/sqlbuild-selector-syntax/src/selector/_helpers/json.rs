use crate::selector::models::{ParsedSelector, SelectionPart, SelectionToken};

/// `text` as a JSON string.
pub(crate) fn quoted(text: &str) -> String {
    let mut out: String = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            control if control.is_control() => {
                out.push_str(&format!("\\u{:04x}", u32::from(control)));
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// One token and its parts as JSON, offsets in UTF-16 code units.
pub(crate) fn token_json(text: &str, token: &SelectionToken) -> String {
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
