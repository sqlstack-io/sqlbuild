//! A linear text check that skips scanning SQL that cannot name a file.

use crate::file_paths::constants::{FILE_PATH_WORDS, FILE_SCAN_KEYWORDS};

/// Whether `sql` may name a file: it holds a quote and a file function, `COPY`, `ATTACH`, or `FROM`/`JOIN` before a quote.
pub(crate) fn may_name_files(sql: &str) -> bool {
    if !sql.contains('\'') {
        return false;
    }
    let lower: String = sql.to_ascii_lowercase();
    FILE_PATH_WORDS.iter().any(|word| lower.contains(word))
        || FILE_SCAN_KEYWORDS
            .iter()
            .any(|keyword| quote_follows(&lower, keyword))
}

/// Whether some `keyword` in `lower` is followed, past whitespace and comments, by a quote.
fn quote_follows(lower: &str, keyword: &str) -> bool {
    lower
        .match_indices(keyword)
        .any(|(at, _)| after_space(&lower.as_bytes()[at + keyword.len()..]).first() == Some(&b'\''))
}

/// `bytes` from its first byte that is not whitespace or inside a comment.
fn after_space(mut bytes: &[u8]) -> &[u8] {
    loop {
        match bytes {
            [first, rest @ ..] if first.is_ascii_whitespace() => bytes = rest,
            [b'-', b'-', rest @ ..] => {
                bytes = rest
                    .iter()
                    .position(|byte| *byte == b'\n')
                    .map_or(&[], |end| &rest[end..]);
            }
            [b'/', b'*', rest @ ..] => {
                bytes = rest
                    .windows(2)
                    .position(|pair| pair == b"*/")
                    .map_or(&[], |end| &rest[end + 2..]);
            }
            _ => return bytes,
        }
    }
}
