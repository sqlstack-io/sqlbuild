//! Where a native parser's gap is, and why the parser cannot read the SQL there.

use crate::analysis_route::models::{GapPosition, GapSite, LocatedGap, ParserGap};
use crate::compiled_project::main::text_position::text_position;
use crate::compiled_project::models::TextPosition;

/// The gap at its line and column in `sql`, and its offset in `source` when the text holds.
pub(crate) fn located(sql: &str, gap: ParserGap, source: Option<&str>) -> LocatedGap {
    let before: &str = sql.get(..gap.offset).unwrap_or(sql);
    let offset: usize = before.chars().count();
    let position: TextPosition = text_position(sql, offset);
    let token: Option<String> = match gap.syntax {
        true => token_at(sql.get(gap.offset..).unwrap_or_default()),
        false => None,
    };
    LocatedGap {
        construct: gap.construct,
        message: gap.message,
        line: position.line,
        column: position.column,
        syntax: gap.syntax,
        source_offset: source.and_then(|source| aligned(sql, offset, source)),
        token,
    }
}

/// Longest token text a syntax error quotes before it is cut short.
const TOKEN_CHARS: usize = 40;

/// The token `rest` starts with: a word, a quoted name or string, or a run of operator characters.
fn token_at(rest: &str) -> Option<String> {
    let rest: &str = rest.trim_start();
    let first: char = rest.chars().next()?;
    let word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '@' | '#');
    let length: usize = if word(first) {
        rest.find(|c: char| !word(c)).unwrap_or(rest.len())
    } else if let Some(close) = match first {
        '\'' | '"' | '`' => Some(first),
        '[' => Some(']'),
        _ => None,
    } {
        rest[1..]
            .find(close)
            .map_or(rest.len(), |end| 1 + end + close.len_utf8())
    } else {
        rest.find(|c: char| !"<>=!|&+-*/%^~:".contains(c))
            .filter(|&end| end > 0)
            .unwrap_or(first.len_utf8())
    };
    let token: &str = &rest[..length];
    Some(match token.chars().nth(TOKEN_CHARS) {
        Some(_) => format!("{}…", token.chars().take(TOKEN_CHARS).collect::<String>()),
        None => token.to_owned(),
    })
}

/// The character of `source` that `derived`'s `offset` came from, when the text before or after holds.
pub(crate) fn aligned(derived: &str, offset: usize, source: &str) -> Option<usize> {
    let derived: Vec<char> = derived.chars().collect();
    let source: Vec<char> = source.chars().collect();
    if offset > derived.len() {
        return None;
    }
    if source.starts_with(&derived[..offset]) {
        return Some(offset);
    }
    source
        .ends_with(&derived[offset..])
        .then(|| source.len() - (derived.len() - offset))
}

/// Why the dialect's native parser cannot read SQL, as P026 words it.
pub(crate) fn unreadable_reason(dialect: &str, gap: &LocatedGap) -> String {
    unreadable_at(dialect, gap, (gap.line, gap.column, ""))
}

/// P001's or P026's text for a gap at its site: the hook and file, then the parser's reason there.
pub(crate) fn sited_reason(dialect: &str, gap: &LocatedGap, site: &GapSite<'_>) -> String {
    let label: String = site
        .label
        .map_or_else(String::new, |label| format!(" {label}"));
    if gap.syntax {
        return format!("{label} {}", syntax_reason(dialect, gap, site));
    }
    let at: (usize, usize, &str) = match site.position {
        GapPosition::File(position) => (position.line, position.column, ""),
        GapPosition::Statement(position) => (position.line, position.column, " of its SQL"),
        GapPosition::Analysed => (gap.line, gap.column, " of the analysed SQL"),
    };
    format!(
        "{label} ({}): {}",
        site.path,
        unreadable_at(dialect, gap, at)
    )
}

/// P001's place and token: `file:line:column` when the file holds the error, else its place in the SQL.
fn syntax_reason(dialect: &str, gap: &LocatedGap, site: &GapSite<'_>) -> String {
    let token: String = gap.token.as_ref().map_or_else(
        || "the end of the SQL".to_owned(),
        |token| format!("`{token}`"),
    );
    let detail: &str = match gap.message.is_empty() {
        true => &gap.construct,
        false => &gap.message,
    };
    let path: &str = site.path;
    let (place, within): (String, String) = match site.position {
        GapPosition::File(at) => (format!("{path}:{}:{}", at.line, at.column), String::new()),
        GapPosition::Statement(at) => (
            path.to_owned(),
            format!(", line {}, column {} of its SQL", at.line, at.column),
        ),
        GapPosition::Analysed => (
            path.to_owned(),
            format!(
                ", line {}, column {} of the analysed SQL",
                gap.line, gap.column
            ),
        ),
    };
    format!("({place}): the {dialect} parser stops at {token}{within}: {detail}")
}

fn unreadable_at(dialect: &str, gap: &LocatedGap, at: (usize, usize, &str)) -> String {
    let (line, column, within) = at;
    let detail: String = if gap.message.is_empty() || gap.message == gap.construct {
        String::new()
    } else {
        format!(": {}", gap.message)
    };
    format!(
        "the {dialect} parser cannot read {} at line {line}, column {column}{within}{detail}",
        gap.construct
    )
}
