//! The statement a PostgreSQL `DO` block runs after taking SQLBuild's state DDL advisory lock.

use crate::ddl_effects::_helpers::code_text::dollar_tag_end;
use crate::ddl_effects::_helpers::matching::{only_whitespace, skip_whitespace};
use crate::ddl_effects::constants::{
    LOCKED_DDL_DO, LOCKED_DDL_END, LOCKED_DDL_EXECUTE, LOCKED_DDL_LOCK, STATEMENT_SEPARATOR,
};

/// The text of a `$tag$...$tag$` literal at `start`, ending at its tag's first repeat, and after.
fn dollar_literal(text: &str, start: usize) -> Option<(&str, usize)> {
    if text.as_bytes().get(start) != Some(&b'$') {
        return None;
    }
    let tag_end: usize = dollar_tag_end(text.as_bytes(), start, true)?;
    let tag: &str = &text[start..tag_end];
    let close: usize = text[tag_end..].find(tag)? + tag_end;
    Some((&text[tag_end..close], close + tag.len()))
}

/// The `ddl` of `DO $t$ BEGIN PERFORM pg_advisory_xact_lock(..); EXECUTE $d$ddl$d$; END $t$`.
pub(crate) fn advisory_locked_ddl(sql: &str) -> Option<&str> {
    let lead: usize = skip_whitespace(sql, 0);
    if !sql[lead..].starts_with(LOCKED_DDL_DO) {
        return None;
    }
    let (body, after_body) = dollar_literal(sql, lead + LOCKED_DDL_DO.len())?;
    let tail: usize = skip_whitespace(sql, after_body);
    let tail_end: usize = tail + usize::from(sql[tail..].starts_with(STATEMENT_SEPARATOR));
    if !only_whitespace(sql, tail_end) {
        return None;
    }
    let key: &str = body.strip_prefix(LOCKED_DDL_LOCK)?;
    let (_, after_key) = dollar_literal(key, 0)?;
    let execute: &str = key[after_key..].strip_prefix(LOCKED_DDL_EXECUTE)?;
    let (ddl, after_ddl) = dollar_literal(execute, 0)?;
    (&execute[after_ddl..] == LOCKED_DDL_END).then_some(ddl)
}
