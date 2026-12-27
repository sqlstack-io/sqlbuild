//! PostgreSQL's native module: SQLBabel's PostgreSQL 18 parser reads its SQL.

use sqlbabel_parse::dialect_tokens;
use sqlbabel_semantics::dialects::constants::POSTGRES;
use sqlbabel_semantics::dialects::types::DialectProfile;
use sqlbabel_syntax::Dialect;
use sqlbabel_syntax::tokens::errors::Error as TokenError;
use sqlbabel_syntax::tokens::models::Token;
use sqlbabel_syntax_postgres::{Parsed, StrictFailure, format_type, parse_strict, parse_type};

use crate::analysis_route::constants::{
    POSTGRES_DIALECT, POSTGRES_TEMPORAL_PRECISION, POSTGRES_TEMPORAL_SPELLINGS,
    POSTGRES_TYPE_SPELLINGS, POSTGRES_UNBOUNDED_STRINGS, UNQUOTED_STUB_PREFIX, UNSCANNED_CONSTRUCT,
};
use crate::analysis_route::models::{ParserGap, PostgresDialect};
use crate::analysis_route::types::NativeDialect;
use crate::type_system::main::normalize_text_type::normalize_text_type;
use crate::type_system::models::{NormalizedType, PythonInteger, TypeDialect, TypeFamily};

impl NativeDialect for PostgresDialect {
    fn name(&self) -> &'static str {
        POSTGRES_DIALECT
    }

    fn stub_prefix(&self) -> &'static str {
        UNQUOTED_STUB_PREFIX
    }

    fn parse(&self, sql: &str) -> Result<Parsed, ParserGap> {
        parse_strict(sql).map_err(|failure| match failure {
            StrictFailure::Parse(error) => ParserGap {
                construct: error.message.clone(),
                message: error.message,
                offset: error.position,
                syntax: error.syntax,
            },
            StrictFailure::Uncovered { position } => ParserGap {
                construct: UNSCANNED_CONSTRUCT.to_owned(),
                message: UNSCANNED_CONSTRUCT.to_owned(),
                offset: position,
                syntax: false,
            },
        })
    }

    fn tokens(&self, sql: &str) -> Result<Vec<Token>, TokenError> {
        dialect_tokens(sql, Dialect::PostgreSQL)
    }

    fn profile(&self) -> &'static dyn DialectProfile {
        &POSTGRES
    }

    /// The comparison shape of the type PostgreSQL names; `None` (unknown) when it cannot name it.
    fn normalize_type(&self, spelling: &str) -> Option<NormalizedType> {
        let parsed = match parse_type(spelling) {
            Ok(parsed) => parsed,
            Err(_refused) => return None,
        };
        let canonical: String = format_type(&parsed)?;
        if let Some(temporal) = temporal_type(&canonical) {
            return Some(temporal);
        }
        Some(normalize_text_type(
            &fallback_spelling(&canonical),
            Some(TypeDialect::Postgres),
        ))
    }

    /// Whether PostgreSQL stores both types alike: TEXT and a VARCHAR without a length hold the same values.
    fn same_type(&self, declared: &NormalizedType, inferred: &NormalizedType) -> bool {
        let unbounded = |normalized: &NormalizedType| {
            normalized.family == TypeFamily::String
                && normalized.length.is_none()
                && POSTGRES_UNBOUNDED_STRINGS.contains(&normalized.normalized_name.as_str())
        };
        declared == inferred || (unbounded(declared) && unbounded(inferred))
    }
}

/// A time or timestamp as PostgreSQL stores it: its precision, 6 when unstated, kept in the comparison.
fn temporal_type(canonical: &str) -> Option<NormalizedType> {
    let (respelt, precision): (&str, &str) =
        POSTGRES_TEMPORAL_SPELLINGS
            .iter()
            .find_map(|(name, zone, respelt)| {
                let precision: &str = canonical.strip_prefix(name)?.strip_suffix(zone)?;
                (precision.is_empty() || precision.starts_with('('))
                    .then_some((*respelt, precision))
            })?;
    let precision: String = match precision {
        "" => POSTGRES_TEMPORAL_PRECISION.to_string(),
        stated => stated.trim_matches(['(', ')']).trim().to_owned(),
    };
    let bare: NormalizedType = normalize_text_type(respelt, Some(TypeDialect::Postgres));
    Some(NormalizedType {
        normalized_name: format!("{}({precision})", bare.normalized_name),
        precision: Some(PythonInteger::from_digits(false, &precision)),
        ..bare
    })
}

/// PostgreSQL's `format_type` name with its multi-word names in the words SQLBuild's fallback reads.
fn fallback_spelling(canonical: &str) -> String {
    for (name, respelt) in POSTGRES_TYPE_SPELLINGS {
        if let Some(rest) = canonical
            .strip_prefix(name)
            .filter(|rest| rest.is_empty() || rest.starts_with(['(', '[']))
        {
            return format!("{respelt}{rest}");
        }
    }
    canonical.to_owned()
}
