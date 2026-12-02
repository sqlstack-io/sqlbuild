//! The relations a SQL Server `EXEC sp_rename` call renames or whose column it renames.

use std::collections::BTreeSet;

use sqlbuild_core::text::main::python_casefold::python_casefold;

use crate::ddl_effects::_helpers::matching::{
    bounded_phrase, only_whitespace, skip_whitespace, whitespace, word,
};
use crate::ddl_effects::_helpers::names::{UnquotedPart, name_key, name_part};
use crate::ddl_effects::constants::{
    EXECUTE_WORDS, SP_RENAME, SP_RENAME_COLUMN_TYPE, SP_RENAME_OBJECT_TYPE, STATEMENT_SEPARATOR,
};
use crate::ddl_effects::models::StatementMetadataEffect;

/// A literal's unescaped text and the position after it: `N'...'` or `'...'`.
fn string_literal(text: &str, start: usize) -> Option<(String, usize)> {
    let bytes: &[u8] = text.as_bytes();
    let open: usize = start + usize::from(matches!(bytes.get(start), Some(b'N' | b'n')));
    if bytes.get(open) != Some(&b'\'') {
        return None;
    }
    let mut value: String = String::new();
    let mut position: usize = open + 1;
    loop {
        let close: usize = text.get(position..)?.find('\'')? + position;
        value.push_str(&text[position..close]);
        if bytes.get(close + 1) != Some(&b'\'') {
            return Some((value, close + 1));
        }
        value.push('\'');
        position = close + 2;
    }
}

/// The literal after a `,` at `position`, allowing whitespace around the comma.
fn next_argument(text: &str, position: usize) -> Option<(String, usize)> {
    let comma: usize = skip_whitespace(text, position);
    if text.as_bytes().get(comma) != Some(&b',') {
        return None;
    }
    string_literal(text, skip_whitespace(text, comma + 1))
}

/// Every dotted part of `name`, which must hold nothing else.
fn name_parts(name: &str) -> Option<Vec<&str>> {
    let mut parts: Vec<&str> = Vec::new();
    let mut start: usize = skip_whitespace(name, 0);
    loop {
        let end: usize = name_part(name, start, UnquotedPart::Statement)?;
        parts.push(&name[start..end]);
        let dot: usize = skip_whitespace(name, end);
        if dot == name.len() {
            return Some(parts);
        }
        if name.as_bytes()[dot] != b'.' {
            return None;
        }
        start = skip_whitespace(name, dot + 1);
    }
}

/// The effect of `EXEC sp_rename`, or `None` when the statement is not one it can read.
pub(crate) fn sp_rename_effect(sql: &str) -> Option<StatementMetadataEffect> {
    let lead: usize = skip_whitespace(sql, 0);
    let after_exec: usize = bounded_phrase(sql, lead, EXECUTE_WORDS)?;
    let procedure: usize = whitespace(sql, after_exec)?;
    let after_procedure: usize = word(sql, procedure, SP_RENAME)?;
    let (object, after_object) = string_literal(sql, whitespace(sql, after_procedure)?)?;
    let (new_name, after_new_name) = next_argument(sql, after_object)?;
    let (object_type, end) = next_argument(sql, after_new_name)
        .unwrap_or_else(|| (SP_RENAME_OBJECT_TYPE.to_owned(), after_new_name));
    let tail: usize = skip_whitespace(sql, end);
    let tail_end: usize = tail + usize::from(sql[tail..].starts_with(STATEMENT_SEPARATOR));
    if !only_whitespace(sql, tail_end) {
        return None;
    }
    let parts: Vec<&str> = name_parts(&object)?;
    let owner: Option<String> = parts
        .len()
        .checked_sub(2)
        .and_then(|index| parts.get(index))
        .map(|part| name_key(part));
    let names: BTreeSet<String> = if object_type.eq_ignore_ascii_case(SP_RENAME_OBJECT_TYPE) {
        let mut renamed: BTreeSet<String> =
            BTreeSet::from([name_key(parts.last()?), python_casefold(&new_name)]);
        renamed.extend(owner);
        renamed
    } else if object_type.eq_ignore_ascii_case(SP_RENAME_COLUMN_TYPE) {
        BTreeSet::from([owner?])
    } else {
        return None;
    };
    Some(StatementMetadataEffect {
        relation_names: names,
        ..StatementMetadataEffect::default()
    })
}
