//! Analysis normalization with a character-offset provenance map.

use crate::relation_markers::main::lateral_start::lateral_start;
use crate::semantic_checks::constants::UDF_NAME_PREFIX;
use crate::sql_tokens::main::reserves_relation_name::reserves_relation_name;
use regex::Regex;
use sqlbuild_sqltext::compiler::main::placeholder_default_edits::placeholder_default_edits;
use sqlbuild_sqltext::resolution::main::over_clause_open::over_clause_open;
use sqlbuild_sqltext::sql_scan::main::dialect_lexical_syntax::dialect_lexical_syntax;
use sqlbuild_sqltext::sql_scan::main::dialect_non_code_ranges::dialect_non_code_ranges;
use sqlbuild_sqltext::sql_scan::main::matching_paren::matching_paren;
use sqlbuild_sqltext::sql_scan::main::non_code_end::non_code_end;
use sqlbuild_sqltext::sql_scan::models::QuotePolicy;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::sync::LazyLock;

const DBT_REF: &str = "dbt_ref";
const UDF: &str = "udf";
/// A hook parameter `@'name'` becomes a string literal with this prefix, as SQLBuild fills it.
const HOOK_PARAMETER_PREFIX: &str = "__sqlbuild_parameter__";
/// Snowflake's second line comment prefix; only Snowflake SQL reaches the variant scan.
const SNOWFLAKE_LINE_COMMENT: &str = "//";
type Edit = (usize, usize, MappedSql);
static REFERENCES: LazyLock<Result<Regex, String>> = LazyLock::new(|| {
    Regex::new(r#"__(ref|seed|source|dbt_ref)\((?:"[^"]+"\s*,\s*)?"([^"]+)"\)"#)
        .map_err(|error| error.to_string())
});
static FUNCTIONS: LazyLock<Result<Regex, String>> = LazyLock::new(|| {
    Regex::new(r#"__(udf|table_fn)\("([A-Za-z_][A-Za-z0-9_]*)"\)\s*"#)
        .map_err(|error| error.to_string())
});
static NATIVE_STUBS: LazyLock<Result<Regex, String>> = LazyLock::new(|| {
    Regex::new(r"__cursor_(start|end)\(\s*\)|@'([A-Za-z_][A-Za-z0-9_]*)'")
        .map_err(|error| error.to_string())
});
static PLACEHOLDERS: LazyLock<Result<Regex, String>> =
    LazyLock::new(|| Regex::new(r"@@@(\w+)").map_err(|error| error.to_string()));
static VARIANT_BASE: LazyLock<Result<Regex, String>> = LazyLock::new(|| {
    Regex::new(r#"(?:[A-Za-z_][A-Za-z0-9_$]*|"(?:""|[^"])+")(?:\.(?:[A-Za-z_][A-Za-z0-9_$]*|"(?:""|[^"])+"))*:(?:[A-Za-z_][A-Za-z0-9_$]*|"(?:""|[^"])+")(?:(?::|\.)(?:[A-Za-z_][A-Za-z0-9_$]*|"(?:""|[^"])+"))*$"#).map_err(|error| error.to_string())
});
static SIMPLE_KEY: LazyLock<Result<Regex, String>> = LazyLock::new(|| {
    Regex::new(r#"^\s*(?:[A-Za-z_][A-Za-z0-9_$]*|"(?:""|[^"])+"|[0-9]+|'(?:''|[^'])*')\s*$"#)
        .map_err(|error| error.to_string())
});

#[derive(Clone)]
pub(super) struct MappedSql {
    pub(super) sql: String,
    /// Empty for text-only callers. A source map always includes the end offset.
    pub(super) offsets: Vec<usize>,
}

impl MappedSql {
    fn new(sql: &str, mapped: bool) -> Self {
        Self {
            sql: sql.to_owned(),
            offsets: if mapped {
                (0..=sql.chars().count()).collect()
            } else {
                Vec::new()
            },
        }
    }

    /// The text from byte `start` to `end`, with `cursor` counting characters along `self.sql`.
    fn slice(&self, cursor: &mut CharCursor, start: usize, end: usize) -> Self {
        if self.offsets.is_empty() {
            return Self::new(&self.sql[start..end], false);
        }
        let first: usize = cursor.at(&self.sql, start);
        let last: usize = cursor.at(&self.sql, end);
        Self {
            sql: self.sql[start..end].to_owned(),
            offsets: self.offsets[first..=last].to_vec(),
        }
    }

    /// The source offset of the character at byte `byte`.
    fn anchor(&self, cursor: &mut CharCursor, byte: usize) -> Option<usize> {
        (!self.offsets.is_empty()).then(|| self.offsets[cursor.at(&self.sql, byte)])
    }

    fn generated(text: String, anchor: Option<usize>) -> Self {
        Self {
            offsets: anchor.map_or_else(Vec::new, |value| vec![value; text.chars().count() + 1]),
            sql: text,
        }
    }

    fn append(&mut self, other: Self) {
        self.sql.push_str(&other.sql);
        self.offsets.pop();
        self.offsets.extend(other.offsets);
    }

    fn edits(self, edits: Vec<(usize, usize, Self)>) -> Self {
        if edits.is_empty() {
            return self;
        }
        let mut cursor: CharCursor = CharCursor::default();
        let mut result = self.slice(&mut cursor, 0, 0);
        let mut previous = 0;
        for (start, end, replacement) in edits {
            result.append(self.slice(&mut cursor, previous, start));
            result.append(replacement);
            previous = end;
        }
        result.append(self.slice(&mut cursor, previous, self.sql.len()));
        result
    }
}

/// The character index of byte offsets read in increasing order, counted on from the last one read.
#[derive(Default)]
struct CharCursor {
    byte: usize,
    chars: usize,
}

impl CharCursor {
    /// The number of characters of `sql` before byte `byte`, which is at or after the last one read.
    fn at(&mut self, sql: &str, byte: usize) -> usize {
        self.chars += sql[self.byte..byte].chars().count();
        self.byte = byte;
        self.chars
    }
}

/// A reserved relation name in `dialect`'s identifier quotes and the case its unquoted names fold to, so the parser reads the relation the reference names.
fn quoted_relation_name(name: MappedSql, dialect: &str) -> MappedSql {
    let dialect: String = dialect.to_ascii_lowercase();
    let quote: &str = if matches!(dialect.as_str(), "bigquery" | "databricks") {
        "`"
    } else {
        "\""
    };
    let folded: String = match dialect.as_str() {
        "snowflake" => name.sql.to_ascii_uppercase(),
        "postgres" | "postgresql" => name.sql.to_ascii_lowercase(),
        _ => name.sql.clone(),
    };
    let start = name.offsets.first().copied();
    let end = name.offsets.last().copied();
    let mut quoted: MappedSql = MappedSql::generated(quote.to_owned(), start);
    quoted.append(MappedSql {
        sql: folded,
        offsets: name.offsets,
    });
    quoted.append(MappedSql::generated(quote.to_owned(), end));
    quoted
}

pub(super) fn normalize(
    sql: &str,
    dialect: &str,
    (stubs, placeholders): (&HashMap<String, String>, &HashMap<String, String>),
    udf_prefix: &str,
    mapped: bool,
) -> Result<MappedSql, String> {
    let mut result = MappedSql::new(sql, mapped);
    let mut edits: Vec<Edit> = Vec::new();
    let mut cursor: CharCursor = CharCursor::default();
    for captures in REFERENCES
        .as_ref()
        .map_err(Clone::clone)?
        .captures_iter(&result.sql)
    {
        let whole = captures.get(0).ok_or("missing reference match")?;
        let name = captures.get(2).ok_or("missing reference name")?;
        let replacement = if &captures[1] != DBT_REF && stubs.contains_key(name.as_str()) {
            MappedSql::generated(
                stubs[name.as_str()].clone(),
                result.anchor(&mut cursor, name.start()),
            )
        } else if reserves_relation_name(dialect, name.as_str()) {
            quoted_relation_name(result.slice(&mut cursor, name.start(), name.end()), dialect)
        } else {
            result.slice(&mut cursor, name.start(), name.end())
        };
        edits.push((whole.start(), whole.end(), replacement));
    }
    result = result.edits(edits);
    let mut edits: Vec<Edit> = Vec::new();
    let mut cursor: CharCursor = CharCursor::default();
    let mut consumed_until = 0;
    let syntax = dialect_lexical_syntax(dialect);
    let non_code = OnceCell::new();
    for captures in FUNCTIONS
        .as_ref()
        .map_err(Clone::clone)?
        .captures_iter(&result.sql)
    {
        let whole = captures.get(0).ok_or("missing function match")?;
        if whole.start() < consumed_until {
            continue;
        }
        if result.sql.as_bytes().get(whole.end()) != Some(&b'(') {
            continue;
        }
        let name = captures.get(2).ok_or("missing function name")?;
        let mut start = whole.start();
        let mut end = whole.end();
        let stub = if &captures[1] == UDF {
            format!("{udf_prefix}{}", name.as_str())
        } else {
            end = matching_paren(result.sql.as_bytes(), whole.end(), QuotePolicy::COMPILER)
                .map_err(|error| format!("invalid table-function analysis input: {error:?}"))?
                + 1;
            if let Some(open) = over_clause_open(&result.sql, end, &syntax.line_comment_prefixes) {
                end = matching_paren(result.sql.as_bytes(), open, QuotePolicy::COMPILER).map_err(
                    |error| format!("invalid table-function partition clause: {error:?}"),
                )? + 1;
            }
            start = lateral_start(&result.sql, start, |index| {
                !non_code
                    .get_or_init(|| dialect_non_code_ranges(&result.sql, &syntax))
                    .iter()
                    .any(|&(range_start, range_end)| range_start <= index && index < range_end)
            })
            .filter(|lateral| *lateral >= consumed_until)
            .unwrap_or(start);
            let default = format!("__sqlbuild_table_function_{}", name.as_str());
            stubs.get(&default).cloned().unwrap_or(default)
        };
        edits.push((
            start,
            end,
            MappedSql::generated(stub, result.anchor(&mut cursor, start)),
        ));
        consumed_until = end;
    }
    result = result.edits(edits);
    if dialect.eq_ignore_ascii_case("snowflake") {
        result = normalize_variant(result)?;
    }
    let mut edits: Vec<Edit> = Vec::new();
    let mut cursor: CharCursor = CharCursor::default();
    for captures in PLACEHOLDERS
        .as_ref()
        .map_err(Clone::clone)?
        .captures_iter(&result.sql)
    {
        if let Some(value) = placeholders.get(&captures[1]) {
            let whole = captures.get(0).ok_or("missing placeholder match")?;
            edits.push((
                whole.start(),
                whole.end(),
                MappedSql::generated(value.clone(), result.anchor(&mut cursor, whole.start())),
            ));
        }
    }
    Ok(result.edits(edits))
}

pub(crate) fn normalize_analysis_sql(
    sql: &str,
    dialect: &str,
    stubs: HashMap<String, String>,
    placeholders: HashMap<String, String>,
) -> Result<String, String> {
    normalize(
        sql,
        dialect,
        (&stubs, &placeholders),
        UDF_NAME_PREFIX,
        false,
    )
    .map(|mapped| mapped.sql)
}

/// Analysis SQL as a native parser reads it, stubs under `stub_prefix` and `relations` renamed.
pub(crate) fn normalize_native_sql(
    sql: &str,
    dialect: &str,
    stub_prefix: &str,
    relations: &HashMap<String, String>,
) -> Result<String, String> {
    native_mapped(sql, dialect, stub_prefix, relations, false).map(|mapped| mapped.sql)
}

/// [`normalize_native_sql`] with placeholder defaults filled, and each character's source in `sql`.
pub(crate) fn normalize_native_sql_mapped(
    sql: &str,
    dialect: &str,
    stub_prefix: &str,
    placeholders: &[(String, String)],
) -> Result<(String, Vec<usize>), String> {
    let native: MappedSql = native_mapped(sql, dialect, stub_prefix, &HashMap::new(), true)?;
    let mut cursor: CharCursor = CharCursor::default();
    let edits: Vec<Edit> = placeholder_default_edits(&native.sql, placeholders)
        .into_iter()
        .map(|(start, end, default)| {
            let anchor = native.anchor(&mut cursor, start);
            (start, end, MappedSql::generated(default.to_owned(), anchor))
        })
        .collect();
    let filled: MappedSql = native.edits(edits);
    Ok((filled.sql, filled.offsets))
}

fn native_mapped(
    sql: &str,
    dialect: &str,
    stub_prefix: &str,
    relations: &HashMap<String, String>,
    mapped: bool,
) -> Result<MappedSql, String> {
    let none: HashMap<String, String> = HashMap::new();
    let udf_prefix: String = format!("{stub_prefix}udf_");
    let normalized: MappedSql = normalize(sql, dialect, (relations, &none), &udf_prefix, mapped)?;
    let stubs: &Regex = NATIVE_STUBS.as_ref()?;
    let non_code = OnceCell::new();
    let mut edits: Vec<Edit> = Vec::new();
    let mut cursor: CharCursor = CharCursor::default();
    for captures in stubs.captures_iter(&normalized.sql) {
        let whole = captures.get(0).ok_or("missing stub match")?;
        let quoted: bool = non_code
            .get_or_init(|| {
                dialect_non_code_ranges(&normalized.sql, &dialect_lexical_syntax(dialect))
            })
            .iter()
            .any(|&(start, end)| start <= whole.start() && whole.start() < end);
        let glued: bool = captures.get(1).is_some()
            && normalized.sql[..whole.start()]
                .chars()
                .next_back()
                .is_some_and(|character| character.is_alphanumeric() || character == '_');
        if quoted || glued {
            continue;
        }
        let text: String = match (captures.get(1), captures.get(2)) {
            (Some(bound), _) => format!("{stub_prefix}cursor_{}()", bound.as_str()),
            (None, Some(parameter)) => format!("'{HOOK_PARAMETER_PREFIX}{}'", parameter.as_str()),
            (None, None) => continue,
        };
        let anchor = normalized.anchor(&mut cursor, whole.start());
        edits.push((
            whole.start(),
            whole.end(),
            MappedSql::generated(text, anchor),
        ));
    }
    Ok(normalized.edits(edits))
}

pub(crate) fn normalize_dialect_sql_mapped(
    sql: &str,
    dialect: &str,
) -> Result<(String, Vec<usize>), String> {
    let input = MappedSql::new(sql, true);
    if !dialect.eq_ignore_ascii_case("snowflake") {
        return Ok((input.sql, input.offsets));
    }
    normalize_variant(input).map(|mapped| (mapped.sql, mapped.offsets))
}

pub(crate) fn normalize_dialect_sql(sql: &str, dialect: &str) -> Result<String, String> {
    if !dialect.eq_ignore_ascii_case("snowflake") {
        return Ok(sql.to_owned());
    }
    normalize_variant(MappedSql::new(sql, false)).map(|mapped| mapped.sql)
}

fn skip_non_code(sql: &str, index: usize) -> Result<Option<usize>, String> {
    if sql[index..].starts_with("$$") {
        return Ok(Some(
            sql[index + 2..]
                .find("$$")
                .map_or(sql.len(), |end| index + 4 + end),
        ));
    }
    if sql[index..].starts_with(SNOWFLAKE_LINE_COMMENT) {
        return Ok(Some(
            sql[index..]
                .find('\n')
                .map_or(sql.len(), |offset| index + offset + 1),
        ));
    }
    non_code_end(
        sql.as_bytes(),
        index,
        QuotePolicy {
            backtick_identifiers: true,
            single_quote_backslash_escapes: true,
            double_quote_backslash_escapes: false,
            dollar_quotes: true,
        },
    )
    .map_err(|error| format!("invalid SQL analysis input: {error:?}"))
}

fn matching_bracket(sql: &str, start: usize) -> Result<Option<usize>, String> {
    let mut depth = 1;
    let mut index = start + 1;
    while index < sql.len() {
        if let Some(end) = skip_non_code(sql, index)? {
            index = end;
            continue;
        }
        match sql.as_bytes()[index] {
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return Ok(Some(index));
                }
            }
            _ => {}
        }
        index += sql[index..].chars().next().map_or(1, char::len_utf8);
    }
    Ok(None)
}

fn normalize_variant(input: MappedSql) -> Result<MappedSql, String> {
    let sql = &input.sql;
    let mut edits: Vec<Edit> = Vec::new();
    let mut cursor: CharCursor = CharCursor::default();
    let mut key_cursor: CharCursor = CharCursor::default();
    let mut index = 0;
    while let Some(offset) = sql.as_bytes()[index..]
        .iter()
        .position(|byte| matches!(*byte, b'[' | b'\'' | b'"' | b'`' | b'$' | b'/' | b'-'))
    {
        index += offset;
        if let Some(end) = skip_non_code(sql, index)? {
            index = end;
            continue;
        }
        if sql.as_bytes()[index] != b'[' {
            index += 1;
            continue;
        }
        let Some(close) = matching_bracket(sql, index)? else {
            index += 1;
            continue;
        };
        if SIMPLE_KEY
            .as_ref()
            .map_err(Clone::clone)?
            .is_match(&sql[index + 1..close])
        {
            index = close + 1;
            continue;
        }
        let key = normalize_variant(input.slice(&mut key_cursor, index + 1, close))?;
        let mut base_end = index;
        loop {
            base_end = sql[..base_end].trim_end().len();
            if !sql[..base_end].ends_with("*/") {
                break;
            }
            let Some(open) = sql[..base_end - 2].rfind("/*") else {
                break;
            };
            base_end = open;
        }
        if let Some(base) = VARIANT_BASE
            .as_ref()
            .map_err(Clone::clone)?
            .find(&sql[..base_end])
        {
            let anchor = input.anchor(&mut cursor, base.start());
            let mut replacement = MappedSql::generated("GET(".to_owned(), anchor);
            replacement.append(input.slice(&mut cursor, base.start(), index));
            replacement.append(MappedSql::generated(
                ", ".to_owned(),
                input.anchor(&mut cursor, index),
            ));
            replacement.append(key);
            replacement.append(MappedSql::generated(
                ")".to_owned(),
                input.anchor(&mut cursor, close),
            ));
            edits.push((base.start(), close + 1, replacement));
        } else if key.sql != sql[index + 1..close] {
            edits.push((index + 1, close, key));
        }
        index = close + 1;
    }
    Ok(input.edits(edits))
}
