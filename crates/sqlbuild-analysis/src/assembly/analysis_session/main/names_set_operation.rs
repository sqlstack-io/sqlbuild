//! Python's `re.search(r"\b(?:UNION|INTERSECT|EXCEPT)\b", sql, re.IGNORECASE) is not None`.

use dagnet_core::text::main::is_word_char::is_word_char;
use regex::Regex;
use std::sync::LazyLock;

use crate::assembly::analysis_session::constants::SET_OPERATION_KEYWORDS;

/// Whether a whole word of `sql` is a set-operation keyword; only ASCII letters fold to its letters.
pub fn names_set_operation(sql: &str) -> bool {
    static ASCII: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"(?i-u:\b(?:{})\b)",
            SET_OPERATION_KEYWORDS.join("|")
        ))
        .expect("set operation keywords")
    });
    if sql.is_ascii() {
        return ASCII.is_match(sql);
    }
    sql.split(|character: char| !is_word_char(character))
        .any(is_set_operation_keyword)
}

/// Whether `word` is a set-operation keyword, ignoring ASCII case.
fn is_set_operation_keyword(word: &str) -> bool {
    SET_OPERATION_KEYWORDS
        .iter()
        .any(|keyword| word.eq_ignore_ascii_case(keyword))
}
