//! The file path sites of DuckDB SQL, found in its tokens.

use sqlbabel_syntax::tokens::models::{Token, TokenType};

use crate::file_paths::constants::{FILE_ATTACH_TYPES, FILE_PATH_FUNCTIONS};
use crate::file_paths::models::FilePathSite;
use sqlbuild_core::char_offsets::main::char_byte_offsets::char_byte_offsets;

/// Tokens that open a query inside parentheses, so a `FROM` there scans a relation.
const QUERY_STARTS: &[TokenType] = &[
    TokenType::Select,
    TokenType::With,
    TokenType::From,
    TokenType::Values,
    TokenType::LParen,
];

/// `sql` read through its byte offset of each character, with one past the end last.
pub(crate) struct CharText<'a> {
    pub(crate) sql: &'a str,
    pub(crate) offsets: Vec<usize>,
}

impl<'a> CharText<'a> {
    pub(crate) fn new(sql: &'a str) -> Self {
        Self {
            sql,
            offsets: char_byte_offsets(sql),
        }
    }

    /// The byte offset of character `at`, or the end when past it.
    pub(crate) fn byte(&self, at: usize) -> usize {
        self.offsets.get(at).copied().unwrap_or(self.sql.len())
    }

    /// The text between characters `start` and `end`.
    pub(crate) fn slice(&self, start: usize, end: usize) -> &'a str {
        &self.sql[self.byte(start)..self.byte(end).max(self.byte(start))]
    }
}

/// Every file path site of `tokens`, scanned from `text`, in the order they are written; a statement is `ATTACH` by its first word, as DuckDB's tokens spell it plainly, its path a file unless a `TYPE` option names another kind of database, and each open bracket records whether it opens a query.
pub(crate) fn sites(text: &CharText<'_>, tokens: &[Token]) -> Vec<FilePathSite> {
    let argument_ends: Vec<usize> = first_argument_ends(tokens);
    let plain_strings: Vec<usize> = next_plain_strings(text, tokens);
    let mut found: Vec<FilePathSite> = Vec::new();
    let mut query_frames: Vec<bool> = Vec::new();
    let mut head: Option<(TokenType, bool)> = None;
    let mut attached: bool = false;
    let mut attach_site: Option<usize> = None;
    for (index, token) in tokens.iter().enumerate() {
        let next: Option<&Token> = tokens.get(index + 1);
        if token.token_type == TokenType::Semicolon {
            query_frames.clear();
            head = None;
            attached = false;
            attach_site = None;
            continue;
        }
        let (statement, attaching): (TokenType, bool) = *head.get_or_insert_with(|| {
            (
                token.token_type,
                text.slice(token.span.start, token.span.end)
                    .eq_ignore_ascii_case("attach"),
            )
        });
        match token.token_type {
            TokenType::LParen | TokenType::LBracket | TokenType::LBrace => query_frames.push(
                token.token_type == TokenType::LParen
                    && next.is_some_and(|next| QUERY_STARTS.contains(&next.token_type)),
            ),
            TokenType::RParen | TokenType::RBracket | TokenType::RBrace => {
                query_frames.pop();
            }
            TokenType::From | TokenType::Join
                if query_frames.last().copied().unwrap_or(true)
                    && !(index > 0 && tokens[index - 1].token_type == TokenType::Distinct) =>
            {
                found.extend(next.and_then(|next| string_site(text, next)));
            }
            TokenType::To if statement == TokenType::Copy && query_frames.is_empty() => {
                found.extend(next.and_then(|next| string_site(text, next)));
            }
            _ if attaching
                && index > 0
                && !attached
                && query_frames.is_empty()
                && is_string(token) =>
            {
                attached = true;
                if let Some(site) = string_site(text, token) {
                    attach_site = Some(found.len());
                    found.push(site);
                }
            }
            _ if attaching
                && query_frames.len() == 1
                && text
                    .slice(token.span.start, token.span.end)
                    .eq_ignore_ascii_case("type")
                && next.is_some_and(|kind| !file_attach_type(text, kind)) =>
            {
                if let Some(at) = attach_site.take() {
                    found.remove(at);
                }
            }
            _ => {}
        }
        if next.is_some_and(|next| next.token_type == TokenType::LParen)
            && file_function(text, token)
            && !(index > 0
                && ends_value(&tokens[index - 1])
                && text
                    .slice(token.span.start, token.span.end)
                    .eq_ignore_ascii_case("glob"))
        {
            let end: usize = argument_ends[index + 1].min(tokens.len());
            let first_plain: Option<&Token> = plain_strings
                .get(index + 2)
                .filter(|&&at| at < end)
                .map(|&at| &tokens[at]);
            found.extend(first_argument_sites(
                text,
                (tokens.get(index + 2..end).unwrap_or_default(), first_plain),
            ));
        }
    }
    found
}

/// Whether `kind`, the word after an `ATTACH` option `TYPE`, names a database kept in a file.
fn file_attach_type(text: &CharText<'_>, kind: &Token) -> bool {
    let word: &str = text
        .slice(kind.span.start, kind.span.end)
        .trim_matches(['\'', '"']);
    FILE_ATTACH_TYPES
        .iter()
        .any(|file_type| word.eq_ignore_ascii_case(file_type))
}

/// Whether `token` ends a value, so a `GLOB` after it is the pattern operator, as in `name GLOB ('*.csv')`.
fn ends_value(token: &Token) -> bool {
    is_string(token)
        || matches!(
            token.token_type,
            TokenType::Var
                | TokenType::Identifier
                | TokenType::QuotedIdentifier
                | TokenType::Number
                | TokenType::RParen
                | TokenType::RBracket
        )
}

/// Whether `token` names a function whose first argument is a file path.
fn file_function(text: &CharText<'_>, token: &Token) -> bool {
    !matches!(
        token.token_type,
        TokenType::String | TokenType::QuotedIdentifier | TokenType::Number
    ) && FILE_PATH_FUNCTIONS.iter().any(|name| {
        text.slice(token.span.start, token.span.end)
            .eq_ignore_ascii_case(name)
    })
}

/// The sites of a file function call's first argument, the tokens after its opening parenthesis, with its first plain string; an expression whose first string is an absolute path or URL, such as `'s3://bucket/' || name` or `format('s3://bucket/{}.csv', name)`, resolves the same anywhere, so it is no site.
fn first_argument_sites(
    text: &CharText<'_>,
    (argument, first_plain): (&[Token], Option<&Token>),
) -> Vec<FilePathSite> {
    match argument {
        [] => Vec::new(),
        [only] if is_string(only) => string_site(text, only).into_iter().collect(),
        [open, items @ .., close]
            if open.token_type == TokenType::LBracket
                && close.token_type == TokenType::RBracket
                && list_of_strings(items) =>
        {
            items
                .iter()
                .filter(|item| is_string(item))
                .filter_map(|item| string_site(text, item))
                .collect()
        }
        [_, assign, ..]
            if matches!(
                assign.token_type,
                TokenType::ColonEq | TokenType::FArrow | TokenType::Eq
            ) =>
        {
            Vec::new()
        }
        _ if first_plain.is_some_and(|first| string_site(text, first).is_none()) => Vec::new(),
        [first, ..] => vec![FilePathSite::Unspliceable {
            start: first.span.start,
            end: argument.last().map_or(first.span.end, |last| last.span.end),
        }],
    }
}

/// For each opening bracket, the index of the comma or closing bracket that ends its first argument, found in one pass; `usize::MAX` for other tokens and brackets never closed.
fn first_argument_ends(tokens: &[Token]) -> Vec<usize> {
    let mut ends: Vec<usize> = vec![usize::MAX; tokens.len()];
    let mut open: Vec<usize> = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        match token.token_type {
            TokenType::LParen | TokenType::LBracket | TokenType::LBrace => open.push(index),
            TokenType::Comma => {
                if let Some(&top) = open.last()
                    && ends[top] == usize::MAX
                {
                    ends[top] = index;
                }
            }
            TokenType::RParen | TokenType::RBracket | TokenType::RBrace => {
                if let Some(top) = open.pop()
                    && ends[top] == usize::MAX
                {
                    ends[top] = index;
                }
            }
            TokenType::Semicolon => {
                for top in open.drain(..) {
                    if ends[top] == usize::MAX {
                        ends[top] = index;
                    }
                }
            }
            _ => {}
        }
    }
    ends
}

/// For each token, the index of the first plain string at or after it, found in one pass from the end; `usize::MAX` when none follows. A nested call's first argument holds every call inside it, so scanning each argument for its first string would take time quadratic in the nesting.
fn next_plain_strings(text: &CharText<'_>, tokens: &[Token]) -> Vec<usize> {
    let mut next: Vec<usize> = vec![usize::MAX; tokens.len()];
    let mut following: usize = usize::MAX;
    for (index, token) in tokens.iter().enumerate().rev() {
        if plain_string(text, token) {
            following = index;
        }
        next[index] = following;
    }
    next
}

/// Whether `items` are strings separated by commas, with an optional trailing comma.
fn list_of_strings(items: &[Token]) -> bool {
    !items.is_empty()
        && items.iter().enumerate().all(|(index, item)| {
            if index % 2 == 0 {
                is_string(item)
            } else {
                item.token_type == TokenType::Comma
            }
        })
}

/// Whether `token` is a string literal of any form.
fn is_string(token: &Token) -> bool {
    matches!(
        token.token_type,
        TokenType::String
            | TokenType::DollarString
            | TokenType::EscapeString
            | TokenType::NationalString
            | TokenType::RawString
    )
}

/// Whether `token` is written as a plain single-quoted string.
fn plain_string(text: &CharText<'_>, token: &Token) -> bool {
    let raw: &str = text.slice(token.span.start, token.span.end);
    token.token_type == TokenType::String
        && raw
            .strip_prefix('\'')
            .and_then(|inner| inner.strip_suffix('\''))
            .is_some()
}

/// The site of string `token` when it names a file: a relative plain string, or any other string form as unspliceable; `None` for a plain string that isn't relative or a token that isn't a string.
fn string_site(text: &CharText<'_>, token: &Token) -> Option<FilePathSite> {
    if !is_string(token) {
        return None;
    }
    let (start, end) = (token.span.start, token.span.end);
    if !plain_string(text, token) {
        return Some(FilePathSite::Unspliceable { start, end });
    }
    let raw: &str = text.slice(start, end);
    let value: String = raw[1..raw.len() - 1].replace("''", "'");
    relative(&value).then_some(FilePathSite::Relative { start, end, value })
}

/// Whether `value` is a path DuckDB reads from its working folder: not absolute, not under `~`, and with no scheme or drive such as `s3:`, `md:` or `C:`.
pub(crate) fn relative(value: &str) -> bool {
    if value.is_empty() || value.starts_with(['/', '\\', '~', ':']) {
        return false;
    }
    let scheme: Option<&str> = value.split_once(':').map(|(scheme, _)| scheme);
    !scheme.is_some_and(|scheme| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
    })
}
