//! Where a word is written in a model header's semantic block, outside quotes and comments.

use sqlbuild_sqltext::sql_scan::main::non_code_end::non_code_end;
use sqlbuild_sqltext::sql_scan::models::QuotePolicy;

use crate::_helpers::file_positions::position;
use crate::semantic_layer::constants::SEMANTIC_KEY;
use dagnet_project::orchestration_files::models::FilePosition;

/// Whether `byte` may be part of a name.
fn is_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Whether the first byte after `index` that is not whitespace is `(`.
fn opens(bytes: &[u8], index: usize) -> bool {
    bytes[index..]
        .iter()
        .find(|byte| !byte.is_ascii_whitespace())
        == Some(&b'(')
}

/// Each offset where `word` is written as a whole word in `text`'s code, with whether `(` follows it.
fn code_offsets(text: &str, word: &str) -> Vec<(usize, bool)> {
    let bytes: &[u8] = text.as_bytes();
    let mut found: Vec<(usize, bool)> = Vec::new();
    let mut index: usize = 0;
    while index < bytes.len() {
        if let Ok(Some(end)) = non_code_end(bytes, index, QuotePolicy::COMPILER) {
            index = end;
            continue;
        }
        if !is_name(bytes[index]) {
            index += 1;
            continue;
        }
        let start: usize = index;
        while index < bytes.len() && is_name(bytes[index]) {
            index += 1;
        }
        if &text[start..index] == word {
            found.push((start, opens(bytes, index)));
        }
    }
    found
}

/// Where `word` is first written after the header's `semantic (` key, preferring where `word (` defines it when `defines`; line 1 when it is not.
pub(crate) fn header_position(contents: &str, word: &str, defines: bool) -> FilePosition {
    let block: usize = code_offsets(contents, SEMANTIC_KEY)
        .into_iter()
        .find_map(|(offset, opened)| opened.then_some(offset))
        .unwrap_or(0);
    let after: Vec<(usize, bool)> = code_offsets(contents, word)
        .into_iter()
        .filter(|(offset, _)| *offset > block)
        .collect();
    let defined: Option<usize> = after
        .iter()
        .find_map(|&(offset, opened)| opened.then_some(offset));
    let first: Option<usize> = after.first().map(|&(offset, _)| offset);
    let chosen: Option<usize> = if defines { defined.or(first) } else { first };
    chosen.map_or(FilePosition { line: 1, column: 1 }, |offset| {
        position(contents, offset)
    })
}
