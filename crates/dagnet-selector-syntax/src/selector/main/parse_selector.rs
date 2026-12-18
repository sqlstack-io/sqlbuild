//! One selector token, parsed or refused with its S-code.

use crate::selector::constants::{
    EMPTY_SELECTOR_CODE, EMPTY_VALUE_CODE, EXPANSION_MARKER, FOLDER_SEPARATOR, KIND_SEPARATOR,
    MISPLACED_MARKER_CODE, MISSING_NAME_CODE, NAME_KIND, PATH_KIND, PATH_SELECTOR_CODE,
    PATH_SEPARATOR, SELECTOR_KINDS, UNKNOWN_KIND_CODE,
};
use crate::selector::errors::SelectorError;
use crate::selector::models::ParsedSelector;

/// Python's `parse_selector` for one token, such as `+tag:finance`, `models/staging` or `a~b+`.
pub fn parse_selector(raw: &str) -> Result<ParsedSelector, SelectorError> {
    let stripped: &str = raw.trim_matches(char::is_whitespace);
    if stripped.is_empty() {
        return Err(error(EMPTY_SELECTOR_CODE, "empty selector".to_owned()));
    }
    let upstream: bool = stripped.starts_with(EXPANSION_MARKER);
    let downstream: bool = stripped.ends_with(EXPANSION_MARKER);
    let core: &str = stripped
        .trim_start_matches(EXPANSION_MARKER)
        .trim_end_matches(EXPANSION_MARKER);
    if core.is_empty() {
        return Err(error(
            MISSING_NAME_CODE,
            format!("selector '{stripped}' has no name after removing '+' markers"),
        ));
    }
    if core.contains(EXPANSION_MARKER) {
        return Err(error(
            MISPLACED_MARKER_CODE,
            format!("selector '{stripped}' contains '+' in an unsupported position"),
        ));
    }
    if let Some((start, end)) = core.split_once(PATH_SEPARATOR) {
        let (start, end) = (
            start.trim_matches(char::is_whitespace),
            end.trim_matches(char::is_whitespace),
        );
        if start.is_empty() || end.is_empty() {
            return Err(error(
                PATH_SELECTOR_CODE,
                format!("path selector '{stripped}' requires names on both sides of '~'"),
            ));
        }
        return Ok(ParsedSelector::Path {
            start: start.to_owned(),
            end: end.to_owned(),
            upstream,
            downstream,
        });
    }
    let (kind, value): (&str, &str) = match core.split_once(KIND_SEPARATOR) {
        Some((prefix, value)) => {
            if !is_selector_kind(prefix) {
                return Err(error(
                    UNKNOWN_KIND_CODE,
                    format!("unknown selector type '{prefix}' in '{stripped}'"),
                ));
            }
            if value.is_empty() {
                return Err(error(
                    EMPTY_VALUE_CODE,
                    format!("selector '{stripped}' has empty value after ':'"),
                ));
            }
            (prefix, value)
        }
        None if core.contains(FOLDER_SEPARATOR) => (PATH_KIND, core.trim_matches(FOLDER_SEPARATOR)),
        None => (NAME_KIND, core),
    };
    Ok(ParsedSelector::Kind {
        kind: kind.to_owned(),
        value: value.to_owned(),
        upstream,
        downstream,
    })
}

fn is_selector_kind(prefix: &str) -> bool {
    SELECTOR_KINDS.contains(&prefix)
}

fn error(code: &'static str, message: String) -> SelectorError {
    SelectorError {
        code,
        message,
        help: None,
    }
}
