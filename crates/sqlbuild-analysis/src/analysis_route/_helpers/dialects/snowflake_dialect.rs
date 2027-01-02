//! Snowflake's native module: SQLBabel's Snowflake parser reads its SQL. Validation only.

use std::num::IntErrorKind;

use sqlbabel_parse::dialect_tokens;
use sqlbabel_parse::{StrictFailure, parse_strict};
use sqlbabel_semantics::dialects::constants::{SNOWFLAKE, SNOWFLAKE_QUOTED_IGNORING_CASE};
use sqlbabel_semantics::dialects::types::DialectProfile;
use sqlbabel_syntax::tokens::errors::Error as TokenError;
use sqlbabel_syntax::tokens::models::Token;
use sqlbabel_syntax::{Dialect, Error, Expression, Parsed};
use sqlbabel_tokenize::TokenizeFailure;

use crate::analysis_route::_helpers::dialects::engine_types::snowflake_engine_type;
use crate::analysis_route::_helpers::dialects::type_spelling::respelt;
use crate::analysis_route::constants::{
    SNOWFLAKE_DIALECT, SNOWFLAKE_TIMESTAMP_PRECISION, SNOWFLAKE_TIMESTAMPS,
    SNOWFLAKE_TYPE_SPELLING, UNQUOTED_STUB_PREFIX, UNSCANNED_CONSTRUCT,
};
use crate::analysis_route::models::{AnalysisInput, ParserGap, SnowflakeDialect};
use crate::analysis_route::types::NativeDialect;
use crate::parse_guard::main::sqlbabel_parse_options::sqlbabel_parse_options;
use crate::type_system::main::normalize_text_type::normalize_text_type;
use crate::type_system::models::{NormalizedType, PythonInteger, TypeDialect, TypeFamily};

impl NativeDialect for SnowflakeDialect {
    fn name(&self) -> &'static str {
        SNOWFLAKE_DIALECT
    }

    fn stub_prefix(&self) -> &'static str {
        UNQUOTED_STUB_PREFIX
    }

    fn parse(&self, sql: &str) -> Result<Parsed, ParserGap> {
        shared_parsed(sql, Dialect::Snowflake)
    }

    fn tokens(&self, sql: &str) -> Result<Vec<Token>, TokenError> {
        dialect_tokens(sql, Dialect::Snowflake)
    }

    fn profile(&self) -> &'static dyn DialectProfile {
        &SNOWFLAKE
    }

    /// Snowflake's profile, with quoted names folded as well under QUOTED_IDENTIFIERS_IGNORE_CASE.
    fn profile_for(&self, input: &AnalysisInput<'_>) -> &'static dyn DialectProfile {
        match input.quoted_ignore_case {
            true => &SNOWFLAKE_QUOTED_IGNORING_CASE,
            false => &SNOWFLAKE,
        }
    }

    /// A timestamp as the type Snowflake stores, its precision defaulted; else the type as Polyglot normalised it, or `None` (unknown) where the text fallback can't match it.
    fn normalize_type(&self, spelling: &str) -> Option<NormalizedType> {
        if let Some(timestamp) = snowflake_timestamp(spelling) {
            return timestamp;
        }
        respelt(spelling, &SNOWFLAKE_TYPE_SPELLING)
            .map(|respelt| normalize_text_type(&respelt, Some(TypeDialect::Snowflake)))
    }

    /// Whether the engine stores both types as one, its synonyms and defaults met.
    fn same_type(&self, declared: &NormalizedType, inferred: &NormalizedType) -> bool {
        snowflake_engine_type(declared) == snowflake_engine_type(inferred)
    }

    /// Whether `inferred` is a NUMBER of scale 0 whose precision fits a declared NUMBER of scale 0.
    fn casts_losslessly(&self, declared: &NormalizedType, inferred: &NormalizedType) -> bool {
        match (
            integer_precision(&snowflake_engine_type(declared)),
            integer_precision(&snowflake_engine_type(inferred)),
        ) {
            (Some(declared), Some(inferred)) => inferred <= declared,
            _ => false,
        }
    }
}

/// `Some` when `spelling` names a Snowflake timestamp: the stored type with its precision, 9 when unstated, or `None` for a precision Snowflake refuses.
fn snowflake_timestamp(spelling: &str) -> Option<Option<NormalizedType>> {
    let written: String = spelling.trim().to_ascii_uppercase();
    let (name, precision): (&str, Option<&str>) = match written.split_once('(') {
        Some((name, rest)) => (name.trim_end(), Some(rest.strip_suffix(')')?.trim())),
        None => (written.as_str(), None),
    };
    let stored: &str = SNOWFLAKE_TIMESTAMPS
        .iter()
        .find(|(_, spellings)| spellings.contains(&name))?
        .0;
    let precision: Option<u32> = match precision {
        None => Some(SNOWFLAKE_TIMESTAMP_PRECISION),
        Some(digits) => match digits.parse::<u32>() {
            Ok(precision) if precision <= SNOWFLAKE_TIMESTAMP_PRECISION => Some(precision),
            Ok(_above_nanoseconds) => None,
            Err(_not_digits) => None,
        },
    };
    Some(precision.map(|precision| NormalizedType {
        normalized_name: format!("{stored}({precision})"),
        family: TypeFamily::Timestamp,
        precision: Some(PythonInteger::from(i64::from(precision))),
        scale: None,
        length: None,
    }))
}

/// Every statement the shared parser reads from `sql`, or its first refusal; syntax when invalid.
pub(crate) fn shared_parsed(sql: &str, dialect: Dialect) -> Result<Parsed, ParserGap> {
    let statements: Vec<Expression> = parse_strict(sql, dialect, &sqlbabel_parse_options())
        .map_err(|failure| match failure {
            StrictFailure::Tokens(
                TokenizeFailure::Uncovered { start, .. } | TokenizeFailure::Overlap { start, .. },
            ) => ParserGap {
                construct: UNSCANNED_CONSTRUCT.to_owned(),
                message: UNSCANNED_CONSTRUCT.to_owned(),
                offset: start,
                syntax: false,
            },
            StrictFailure::Parse(error)
            | StrictFailure::Tokens(TokenizeFailure::Tokenizer(error)) => {
                let offset: usize = error.start().map_or(0, |characters| {
                    sql.char_indices()
                        .nth(characters)
                        .map_or(sql.len(), |(byte, _)| byte)
                });
                let syntax: bool = matches!(error, Error::Syntax { .. });
                let message: String = unplaced(error);
                ParserGap {
                    construct: message.clone(),
                    message,
                    offset,
                    syntax,
                }
            }
        })?;
    Ok(Parsed {
        statements,
        gaps: Vec::new(),
    })
}

/// The parser's message without its own line and column, which P026 reports from the offset.
fn unplaced(error: Error) -> String {
    match error {
        Error::Tokenize { message, .. }
        | Error::Parse { message, .. }
        | Error::Syntax { message, .. } => message,
        other => other.to_string(),
    }
}

/// The precision of a scale-0 Snowflake NUMBER; one too large for `u32` counts as `u32::MAX`.
fn integer_precision(normalized: &NormalizedType) -> Option<u32> {
    if normalized.family != TypeFamily::Decimal
        || normalized
            .scale
            .as_ref()
            .is_none_or(|scale| !scale.is_zero())
    {
        return None;
    }
    match normalized.precision.as_ref()?.as_str().parse::<u32>() {
        Ok(precision) => Some(precision),
        Err(error) if *error.kind() == IntErrorKind::PosOverflow => Some(u32::MAX),
        Err(_) => None,
    }
}
