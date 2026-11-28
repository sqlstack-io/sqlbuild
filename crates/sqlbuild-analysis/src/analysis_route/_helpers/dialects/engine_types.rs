//! The type each engine stores for a normalized type: its documented synonyms and defaults met.

use crate::analysis_route::constants::{
    BARE_TIME_NAME, BIGQUERY_DEFAULT_DECIMALS, BLANK_PADDED_CHAR_NAME, DATETIME_NAME,
    SNOWFLAKE_DEFAULT_PRECISION, TSQL_DEFAULT_PRECISION, TSQL_TEMPORAL_PRECISION,
    TSQL_TEMPORAL_TYPES,
};
use crate::type_system::models::{NormalizedType, PythonInteger, TypeFamily};

/// DuckDB's integer, float, boolean, timestamp and blob aliases, by the type DuckDB stores.
const DUCKDB_ALIASES: [(&str, TypeFamily, &[&str]); 8] = [
    ("INTEGER", TypeFamily::Integer, &["INT", "INT4", "SIGNED"]),
    ("BIGINT", TypeFamily::Integer, &["INT8", "LONG"]),
    ("SMALLINT", TypeFamily::Integer, &["INT2", "SHORT"]),
    ("TINYINT", TypeFamily::Integer, &["INT1"]),
    ("FLOAT", TypeFamily::Float, &["REAL", "FLOAT4"]),
    ("DOUBLE", TypeFamily::Float, &["FLOAT8"]),
    ("BOOLEAN", TypeFamily::Boolean, &["BOOL", "LOGICAL"]),
    ("BLOB", TypeFamily::Other, &["VARBINARY", "BYTEA", "BINARY"]),
];
/// DuckDB's precision and scale of a DECIMAL written without them.
const DUCKDB_DEFAULT_DECIMAL: (i64, i64) = (18, 3);
/// Snowflake's float names, all one 64-bit type.
const SNOWFLAKE_FLOATS: [&str; 4] = ["FLOAT", "FLOAT4", "FLOAT8", "DOUBLE"];
/// Snowflake's fixed-point types of precision 38 and scale 0 that SQLBuild leaves unnormalized.
const SNOWFLAKE_INTEGER_NAMES: [&str; 1] = ["BYTEINT"];
/// Snowflake's single-character string types, whose default length is 1.
const SNOWFLAKE_CHARACTER_NAMES: [&str; 3] = ["CHAR", "CHARACTER", "NCHAR"];
/// The fractional-second precision Snowflake gives a TIME written without one.
const SNOWFLAKE_TIME_PRECISION: &str = "TIME(9)";

/// The type DuckDB stores for `normalized`: string lengths dropped, aliases and defaults met.
pub(crate) fn duckdb_engine_type(normalized: &NormalizedType) -> NormalizedType {
    let name: &str = &normalized.normalized_name;
    if normalized.family == TypeFamily::String || name == BLANK_PADDED_CHAR_NAME {
        return named("VARCHAR", TypeFamily::String);
    }
    if name == DATETIME_NAME {
        return named("TIMESTAMP", TypeFamily::Timestamp);
    }
    if name.starts_with("DECIMAL") {
        let (precision, scale) = match (&normalized.precision, &normalized.scale) {
            (None, _) => (
                PythonInteger::from(DUCKDB_DEFAULT_DECIMAL.0),
                PythonInteger::from(DUCKDB_DEFAULT_DECIMAL.1),
            ),
            (Some(precision), scale) => (
                precision.clone(),
                scale.clone().unwrap_or_else(|| PythonInteger::from(0)),
            ),
        };
        return decimal(precision, scale);
    }
    DUCKDB_ALIASES
        .iter()
        .find(|(stored, _, aliases)| *stored == name || aliases.contains(&name))
        .map_or_else(
            || normalized.clone(),
            |(stored, family, _)| named(stored, *family),
        )
}

/// The type Snowflake stores for `normalized`: synonyms and default lengths and precisions met.
pub(crate) fn snowflake_engine_type(normalized: &NormalizedType) -> NormalizedType {
    let name: &str = &normalized.normalized_name;
    if SNOWFLAKE_INTEGER_NAMES.contains(&name) {
        return decimal(PythonInteger::from(38), PythonInteger::from(0));
    }
    if normalized.family == TypeFamily::Decimal {
        return decimal(
            normalized
                .precision
                .clone()
                .unwrap_or_else(|| PythonInteger::from(SNOWFLAKE_DEFAULT_PRECISION)),
            normalized
                .scale
                .clone()
                .unwrap_or_else(|| PythonInteger::from(0)),
        );
    }
    if SNOWFLAKE_FLOATS.contains(&name) {
        return named("FLOAT", TypeFamily::Float);
    }
    if name == BARE_TIME_NAME {
        return named(SNOWFLAKE_TIME_PRECISION, normalized.family);
    }
    let character: bool = SNOWFLAKE_CHARACTER_NAMES
        .iter()
        .any(|character| name.split('(').next() == Some(*character));
    if character || normalized.family == TypeFamily::String {
        let length: PythonInteger = normalized
            .length
            .clone()
            .unwrap_or_else(|| PythonInteger::from(if character { 1 } else { 16_777_216 }));
        return NormalizedType {
            normalized_name: format!("VARCHAR({length})"),
            family: TypeFamily::String,
            precision: None,
            scale: None,
            length: Some(length),
        };
    }
    normalized.clone()
}

/// The type BigQuery stores for `normalized`: a NUMERIC or BIGNUMERIC, named so, with its default precision and scale.
pub(crate) fn bigquery_engine_type(normalized: &NormalizedType) -> NormalizedType {
    let name: &str = &normalized.normalized_name;
    let Some((base, precision, scale)) = BIGQUERY_DEFAULT_DECIMALS
        .iter()
        .find(|(base, _, _)| name.split('(').next() == Some(*base))
    else {
        return normalized.clone();
    };
    let (precision, scale): (PythonInteger, PythonInteger) =
        match (&normalized.precision, &normalized.scale) {
            (None, _) => (PythonInteger::from(*precision), PythonInteger::from(*scale)),
            (Some(precision), scale) => (
                precision.clone(),
                scale.clone().unwrap_or_else(|| PythonInteger::from(0)),
            ),
        };
    NormalizedType {
        normalized_name: format!("{base}({precision},{scale})"),
        family: TypeFamily::Decimal,
        precision: Some(precision),
        scale: Some(scale),
        length: None,
    }
}

/// The type SQL Server stores for `normalized`: a DECIMAL's default precision and scale, and the default fractional seconds of its time types.
pub(crate) fn tsql_engine_type(normalized: &NormalizedType) -> NormalizedType {
    if normalized.family == TypeFamily::Decimal {
        return decimal(
            normalized
                .precision
                .clone()
                .unwrap_or_else(|| PythonInteger::from(TSQL_DEFAULT_PRECISION)),
            normalized
                .scale
                .clone()
                .unwrap_or_else(|| PythonInteger::from(0)),
        );
    }
    let name: &str = &normalized.normalized_name;
    let (base, precision): (&str, Option<&str>) = match name.split_once('(') {
        Some((base, rest)) => (base, rest.strip_suffix(')')),
        None => (name, None),
    };
    let Some((stored, family)) = TSQL_TEMPORAL_TYPES
        .iter()
        .find(|(stored, _)| *stored == base)
    else {
        return normalized.clone();
    };
    let precision: String =
        precision.map_or_else(|| TSQL_TEMPORAL_PRECISION.to_string(), str::to_owned);
    named(&format!("{stored}({precision})"), *family)
}

fn named(name: &str, family: TypeFamily) -> NormalizedType {
    NormalizedType {
        normalized_name: name.to_owned(),
        family,
        precision: None,
        scale: None,
        length: None,
    }
}

fn decimal(precision: PythonInteger, scale: PythonInteger) -> NormalizedType {
    NormalizedType {
        normalized_name: format!("DECIMAL({precision},{scale})"),
        family: TypeFamily::Decimal,
        precision: Some(precision),
        scale: Some(scale),
        length: None,
    }
}
