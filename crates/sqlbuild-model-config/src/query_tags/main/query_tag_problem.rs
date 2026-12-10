//! Why a `query_tag` text would be refused or cut by the project's warehouse, if it would.

use crate::query_tags::constants::{
    BIGQUERY_ADAPTER, BIGQUERY_LABEL_CHARACTERS, QUERY_TAG_CHARACTERS, QUERY_TAG_KEY,
};

/// What is wrong with `text` as a `query_tag` on `adapter`, or `None` when every warehouse keeps it whole.
#[must_use]
pub fn query_tag_problem(text: &str, adapter: Option<&str>) -> Option<String> {
    let characters: usize = text.chars().count();
    if text.trim().is_empty() {
        return Some(format!("{QUERY_TAG_KEY} must not be empty"));
    }
    if characters > QUERY_TAG_CHARACTERS {
        return Some(format!(
            "{QUERY_TAG_KEY} is {characters} characters; the limit is {QUERY_TAG_CHARACTERS}"
        ));
    }
    if adapter != Some(BIGQUERY_ADAPTER) {
        return None;
    }
    if characters > BIGQUERY_LABEL_CHARACTERS {
        return Some(format!(
            "{QUERY_TAG_KEY} is {characters} characters; a BigQuery label value holds at most \
             {BIGQUERY_LABEL_CHARACTERS}"
        ));
    }
    text.chars()
        .any(|character| {
            !(character.is_ascii_lowercase()
                || character.is_ascii_digit()
                || "_-".contains(character))
        })
        .then(|| {
            format!(
                "{QUERY_TAG_KEY} {text:?} is not a BigQuery label value; use lowercase letters \
                 a-z, digits, `_` and `-`"
            )
        })
}
