//! The names an expression over metrics reads: words outside quotes that call nothing and are no SQL word.

use sqlbuild_sqltext::sql_scan::main::quote_end::quote_end;
use sqlbuild_sqltext::sql_scan::models::QuotePolicy;

use crate::semantic_layer::constants::{
    CAST_OPERATOR, CAST_WORD, EXTRACT_WORD, GRAINS, SQL_WORDS, YEAR_GRAIN,
};

/// Whether `byte` may continue a name.
fn continues_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'.'
}

/// Whether the first byte after `index` that is not whitespace is `(`.
fn calls(bytes: &[u8], index: usize) -> bool {
    bytes[index..]
        .iter()
        .find(|byte| !byte.is_ascii_whitespace())
        == Some(&b'(')
}

/// Whether `word` names a time grain, as `extract(day from ...)` writes one.
fn is_grain_word(word: &str) -> bool {
    word == YEAR_GRAIN || GRAINS.contains(&word)
}

/// The index after the name or number starting at `index`.
fn word_end(bytes: &[u8], mut index: usize) -> usize {
    while index < bytes.len() && continues_name(bytes[index]) {
        index += 1;
    }
    index
}

/// Each name `expression` reads, in order: `revenue`, or `orders.revenue`; a type after `AS` or `::` and the field `extract(` takes are skipped.
pub(crate) fn read_names(expression: &str) -> Vec<String> {
    let bytes: &[u8] = expression.as_bytes();
    let mut names: Vec<String> = Vec::new();
    let mut in_type: bool = false;
    let mut field_next: bool = false;
    let mut index: usize = 0;
    while index < bytes.len() {
        let byte: u8 = bytes[index];
        if bytes[index..].starts_with(CAST_OPERATOR.as_bytes()) {
            in_type = true;
            index += CAST_OPERATOR.len();
            continue;
        }
        if byte == b'\'' || byte == b'"' {
            index = quote_end(bytes, index, QuotePolicy::COMPILER).unwrap_or(bytes.len());
            in_type = false;
            continue;
        }
        if byte.is_ascii_digit() {
            index = word_end(bytes, index);
            continue;
        }
        if !(byte.is_ascii_alphabetic() || byte == b'_') {
            in_type &= byte.is_ascii_whitespace();
            index += 1;
            continue;
        }
        let start: usize = index;
        index = word_end(bytes, index);
        let word: &str = &expression[start..index];
        let lowered: String = word.to_ascii_lowercase();
        let skipped: bool = in_type
            || field_next
            || calls(bytes, index)
            || SQL_WORDS.contains(&lowered.as_str())
            || is_grain_word(&lowered);
        field_next = lowered == EXTRACT_WORD;
        in_type |= lowered == CAST_WORD;
        if !skipped {
            names.push(word.to_owned());
        }
    }
    names
}
