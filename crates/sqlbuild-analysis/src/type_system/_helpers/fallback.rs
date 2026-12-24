//! Python's `_normalize_with_fallback`: type text normalized without a parser.

use crate::type_system::_helpers::python_text::{
    remove_python_space, split_type_and_params, upper,
};
use crate::type_system::constants::{
    BIGNUMERIC_TYPE_NAME, BOOLEAN_TYPE_NAMES, DATE_TYPE_NAME, DATETIME_TYPE_NAME,
    DECIMAL_TYPE_NAMES, DEFAULT_TEXT_LENGTH, DIALECT_TYPE_NAMES, FIXED_PRECISION_DECIMAL_TYPES,
    FLOAT_TYPE_NAMES, INTEGER_PRECISION, INTEGER_SCALE, INTEGER_SIGN_WORDS, INTEGER_TYPE_NAMES,
    MAX_LENGTH_SUFFIX, MONEY_TYPE_DIALECTS, MONEY_TYPE_NAMES, NORMALIZED_LTZ_INPUT_TYPE_NAME,
    NORMALIZED_NTZ_INPUT_TYPE_NAMES, NORMALIZED_TZ_INPUT_TYPE_NAME, OFFSET_TIMESTAMP_TYPE_NAMES,
    PRECISE_DATETIME_TYPE_NAMES, SIZED_TEXT_TYPE_NAMES, STRING_TYPE_NAMES, TEXT_TYPE_NAME,
    TIMESTAMP_TYPE_TOKEN, TRANSPARENT_TYPE_WRAPPERS, UNBOUNDED_TEXT_TYPE_NAMES, VARCHAR_TYPE_NAME,
    WIDE_DATE_TYPE_NAMES,
};
use crate::type_system::models::{NormalizedType, PythonInteger, TypeDialect, TypeFamily};

/// Normalize type text as Python's `_normalize_with_fallback` does.
pub(crate) fn normalize_with_fallback(
    type_sql: &str,
    dialect: Option<TypeDialect>,
) -> NormalizedType {
    let normalized: String = remove_python_space(str::trim(&upper(type_sql)));
    if accepts_every_name(dialect)
        && let Some(wrapped) = wrapped_type(&normalized)
    {
        return NormalizedType {
            normalized_name: normalized.clone(),
            ..normalize_with_fallback(wrapped, dialect)
        };
    }
    let (base_type, params) = split_type_and_params(&normalized);
    if !dialect_accepts(base_type, dialect) {
        return simple(&normalized, TypeFamily::Other);
    }
    let first: Option<PythonInteger> = params.first().cloned();
    let second: Option<PythonInteger> = params.get(1).cloned();
    let snowflake: bool = dialect == Some(TypeDialect::Snowflake);
    let bigquery: bool = dialect == Some(TypeDialect::BigQuery);

    if integer_name(base_type) {
        if snowflake {
            return snowflake_integer();
        }
        let name: &str = if bigquery { "INT64" } else { base_type };
        return simple(name, TypeFamily::Integer);
    }
    if let Some((_, precision)) = FIXED_PRECISION_DECIMAL_TYPES
        .iter()
        .find(|(name, _)| *name == base_type)
    {
        return NormalizedType {
            normalized_name: normalized.clone(),
            family: TypeFamily::Decimal,
            precision: Some((*precision).into()),
            scale: first,
            length: None,
        };
    }
    if MONEY_TYPE_NAMES.contains(&base_type)
        && dialect.is_some_and(|dialect| MONEY_TYPE_DIALECTS.contains(&dialect))
    {
        return simple(base_type, TypeFamily::Decimal);
    }
    if DECIMAL_TYPE_NAMES.contains(&base_type) {
        let (mut precision, mut scale) = (first, second);
        if snowflake && precision.is_none() {
            precision = Some(INTEGER_PRECISION.into());
            scale = Some(INTEGER_SCALE.into());
        }
        let base_name: &str = if bigquery {
            if base_type == BIGNUMERIC_TYPE_NAME {
                "BIGNUMERIC"
            } else {
                "NUMERIC"
            }
        } else if snowflake {
            "DECIMAL"
        } else {
            base_type
        };
        let normalized_name: String = match (&precision, &scale) {
            (Some(precision), Some(scale)) => format!("{base_name}({precision},{scale})"),
            (Some(precision), None) => format!("{base_name}({precision})"),
            _ => base_name.to_owned(),
        };
        return NormalizedType {
            normalized_name,
            family: TypeFamily::Decimal,
            precision,
            scale,
            length: None,
        };
    }
    if FLOAT_TYPE_NAMES.contains(&base_type) {
        let name: &str = if bigquery { "FLOAT64" } else { base_type };
        return simple(name, TypeFamily::Float);
    }
    if STRING_TYPE_NAMES.contains(&base_type) {
        let mut length: Option<PythonInteger> = first;
        let base_name: &str = if bigquery {
            "STRING"
        } else if snowflake && base_type == TEXT_TYPE_NAME
            || length.is_some() && SIZED_TEXT_TYPE_NAMES.contains(&base_type)
        {
            VARCHAR_TYPE_NAME
        } else {
            base_type
        };
        let mut normalized_name: String = match &length {
            Some(length) => format!("{base_name}({length})"),
            None if dialect == Some(TypeDialect::Tsql)
                && normalized.strip_prefix(base_type) == Some(MAX_LENGTH_SUFFIX) =>
            {
                format!("{base_name}{MAX_LENGTH_SUFFIX}")
            }
            None => base_name.to_owned(),
        };
        if snowflake && UNBOUNDED_TEXT_TYPE_NAMES.contains(&base_type) {
            let bounded: PythonInteger = python_or_default(length);
            normalized_name = format!("VARCHAR({bounded})");
            length = Some(bounded);
        }
        return NormalizedType {
            normalized_name,
            family: TypeFamily::String,
            precision: None,
            scale: None,
            length,
        };
    }
    if BOOLEAN_TYPE_NAMES.contains(&base_type) {
        let name: &str = if bigquery { "BOOL" } else { base_type };
        return simple(name, TypeFamily::Boolean);
    }
    let top_level: &str = base_type
        .split(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
        .next()
        .unwrap_or(base_type);
    if top_level.contains(TIMESTAMP_TYPE_TOKEN) {
        return simple(
            &timestamp_normalized_name(base_type, dialect),
            TypeFamily::Timestamp,
        );
    }
    if base_type == DATE_TYPE_NAME || WIDE_DATE_TYPE_NAMES.contains(&base_type) {
        return simple(base_type, TypeFamily::Date);
    }
    if base_type == DATETIME_TYPE_NAME {
        return simple(base_type, TypeFamily::Datetime);
    }
    if PRECISE_DATETIME_TYPE_NAMES.contains(&base_type) {
        return simple(&normalized, TypeFamily::Datetime);
    }
    if OFFSET_TIMESTAMP_TYPE_NAMES.contains(&base_type) {
        return simple(&normalized, TypeFamily::Timestamp);
    }
    simple(&normalized, TypeFamily::Other)
}

/// Whether `dialect` accepts the type name `name`: a dialect that refuses it gives it no family.
pub(crate) fn dialect_accepts(name: &str, dialect: Option<TypeDialect>) -> bool {
    let Some(dialect) = dialect.filter(|dialect| !accepts_every_name(Some(*dialect))) else {
        return true;
    };
    !INTEGER_SIGN_WORDS
        .iter()
        .any(|word| signed_integer_name(name, word))
        && DIALECT_TYPE_NAMES
            .iter()
            .find(|(listed, _)| *listed == name)
            .is_none_or(|(_, dialects)| dialects.contains(&dialect))
}

/// Whether `dialect` takes every type name: ClickHouse and SQLite, which have no type dialect, and the generic one.
fn accepts_every_name(dialect: Option<TypeDialect>) -> bool {
    dialect.is_none_or(|dialect| dialect == TypeDialect::Generic)
}

/// The scalar inside ClickHouse's `Nullable(T)` or `LowCardinality(T)`, where ClickHouse accepts it.
fn wrapped_type(normalized: &str) -> Option<&str> {
    let inner: &str = TRANSPARENT_TYPE_WRAPPERS.iter().find_map(|(open, close)| {
        normalized
            .strip_prefix(open)
            .and_then(|rest| rest.strip_suffix(close))
    })?;
    (!TRANSPARENT_TYPE_WRAPPERS
        .iter()
        .any(|(open, _)| inner.starts_with(open)))
    .then_some(inner)
}

/// Whether `name` is an integer type name, alone or with a sign word before or after it.
fn integer_name(name: &str) -> bool {
    INTEGER_TYPE_NAMES.contains(&name)
        || INTEGER_SIGN_WORDS
            .iter()
            .any(|word| signed_integer_name(name, word))
}

/// Whether `name` is an integer type name with `word` after or before it, as in `INTUNSIGNED`.
fn signed_integer_name(name: &str, word: &str) -> bool {
    name.strip_suffix(word)
        .or_else(|| name.strip_prefix(word))
        .is_some_and(|rest| INTEGER_TYPE_NAMES.contains(&rest))
}

/// Python's `_timestamp_normalized_name`: Snowflake spells its timestamp aliases one way.
pub(crate) fn timestamp_normalized_name(
    normalized_name: &str,
    dialect: Option<TypeDialect>,
) -> String {
    if dialect != Some(TypeDialect::Snowflake) {
        return normalized_name.to_owned();
    }
    let compact: String = normalized_name.replace('_', "");
    if NORMALIZED_NTZ_INPUT_TYPE_NAMES.contains(&compact.as_str()) {
        return "TIMESTAMP_NTZ".to_owned();
    }
    if compact == NORMALIZED_LTZ_INPUT_TYPE_NAME {
        return "TIMESTAMP_LTZ".to_owned();
    }
    if compact == NORMALIZED_TZ_INPUT_TYPE_NAME {
        return "TIMESTAMP_TZ".to_owned();
    }
    normalized_name.to_owned()
}

/// Snowflake's integers: `DECIMAL(38,0)`.
pub(crate) fn snowflake_integer() -> NormalizedType {
    NormalizedType {
        normalized_name: format!("DECIMAL({INTEGER_PRECISION},{INTEGER_SCALE})"),
        family: TypeFamily::Decimal,
        precision: Some(INTEGER_PRECISION.into()),
        scale: Some(INTEGER_SCALE.into()),
        length: None,
    }
}

/// Python's `length or DEFAULT_TEXT_LENGTH`: a missing or zero length takes the default.
pub(crate) fn python_or_default(length: Option<PythonInteger>) -> PythonInteger {
    match length {
        Some(length) if !length.is_zero() => length,
        _ => DEFAULT_TEXT_LENGTH.into(),
    }
}

pub(crate) fn simple(name: &str, family: TypeFamily) -> NormalizedType {
    NormalizedType {
        normalized_name: name.to_owned(),
        family,
        precision: None,
        scale: None,
        length: None,
    }
}
