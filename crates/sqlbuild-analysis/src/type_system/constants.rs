//! Type names and defaults that decide a normalized type's family and spelling.

use crate::type_system::_helpers::spelling::SpellingDialect;
use crate::type_system::models::TypeDialect;

pub(crate) const BOOLEAN_TYPE_NAMES: &[&str] = &["BOOL", "BOOLEAN", "LOGICAL"];
pub(crate) const DATE_TYPE_NAME: &str = "DATE";
/// Dates with a wider range than `DATE`.
pub(crate) const WIDE_DATE_TYPE_NAMES: &[&str] = &["DATE32"];
pub(crate) const DATETIME_TYPE_NAME: &str = "DATETIME";
/// Date and time types without a time zone offset, normalized with their precision.
pub(crate) const PRECISE_DATETIME_TYPE_NAMES: &[&str] =
    &["DATETIME2", "DATETIME64", "SMALLDATETIME"];
/// Timestamps that store a time zone offset, normalized with their precision.
pub(crate) const OFFSET_TIMESTAMP_TYPE_NAMES: &[&str] = &["DATETIMEOFFSET"];
pub(crate) const DECIMAL_TYPE_NAMES: &[&str] = &[
    "BIGDECIMAL",
    "BIGNUMERIC",
    "DEC",
    "DECIMAL",
    "FIXED",
    "NUMBER",
    "NUMERIC",
];
/// Currency types: decimals in the dialects that have them.
pub(crate) const MONEY_TYPE_NAMES: &[&str] = &["MONEY", "SMALLMONEY"];
pub(crate) const MONEY_TYPE_DIALECTS: &[TypeDialect] = &[TypeDialect::Postgres, TypeDialect::Tsql];
/// Decimals of a fixed precision whose one parameter is the scale.
pub(crate) const FIXED_PRECISION_DECIMAL_TYPES: &[(&str, i64)] = &[
    ("DECIMAL32", 9),
    ("DECIMAL64", 18),
    ("DECIMAL128", 38),
    ("DECIMAL256", 76),
];
pub(crate) const FLOAT_TYPE_NAMES: &[&str] = &[
    "DOUBLE", "FLOAT", "FLOAT32", "FLOAT4", "FLOAT64", "FLOAT8", "REAL", "SINGLE",
];
pub(crate) const INTEGER_TYPE_NAMES: &[&str] = &[
    "BIGINT",
    "BIGNUM",
    "BYTE",
    "BYTEINT",
    "INT",
    "INT1",
    "INT128",
    "INT16",
    "INT2",
    "INT256",
    "INT32",
    "INT4",
    "INT64",
    "INT8",
    "INTEGER",
    "LONG",
    "MEDIUMINT",
    "SET",
    "SHORT",
    "SIGNED",
    "SMALLINT",
    "TINYINT",
    "UBIGINT",
    "UHUGEINT",
    "UINT128",
    "UINT16",
    "UINT256",
    "UINT32",
    "UINT64",
    "UINT8",
    "UINTEGER",
    "UNSIGNED",
    "USMALLINT",
    "UTINYINT",
    "VARINT",
    "YEAR",
];
/// Words an integer type name may carry before or after it, as in `INT UNSIGNED`.
pub(crate) const INTEGER_SIGN_WORDS: &[&str] = &["UNSIGNED", "SIGNED"];
/// Dialects whose spelling of a type is the type the engine stores it as, such as `Nullable(String)`.
pub(crate) const STORED_SPELLING_DIALECTS: &[SpellingDialect] =
    &[SpellingDialect::ClickHouse, SpellingDialect::Tsql];
/// The wrappers ClickHouse accepts around a scalar, which keep its family: each opening and closing.
pub(crate) const TRANSPARENT_TYPE_WRAPPERS: &[(&str, &str)] = &[
    ("LOWCARDINALITY(NULLABLE(", "))"),
    ("LOWCARDINALITY(", ")"),
    ("NULLABLE(", ")"),
];
/// The deepest type nesting SQLBuild reads: SQLBabel's syntax tree depth.
pub(crate) const MAX_TYPE_NESTING: usize = 512;
/// The type nesting read on the caller's stack; deeper types get their own.
pub(crate) const SHALLOW_TYPE_NESTING: usize = 32;
/// The stack a more deeply nested type is read and normalized on.
pub(crate) const DEEP_TYPE_STACK_BYTES: usize = 32 * 1024 * 1024;
/// The tag of a type name no dialect gives its own shape.
pub(crate) const CUSTOM_TYPE_TAG: &str = "CUSTOM";
pub(crate) const STRING_TYPE_NAMES: &[&str] = &[
    "BPCHAR",
    "CHAR",
    "CHARACTER",
    "CHARACTERLARGEOBJECT",
    "CHARACTERVARYING",
    "CHARLARGEOBJECT",
    "CHARVARYING",
    "CLOB",
    "FIXEDSTRING",
    "LONGTEXT",
    "MEDIUMTEXT",
    "NATIONALCHAR",
    "NATIONALCHARACTER",
    "NATIONALCHARACTERLARGEOBJECT",
    "NATIONALCHARACTERVARYING",
    "NATIONALCHARVARYING",
    "NATIVECHARACTER",
    "NCHAR",
    "NCHARLARGEOBJECT",
    "NCHARVARYING",
    "NVARCHAR",
    "STRING",
    "TEXT",
    "TINYTEXT",
    "VARCHAR",
    "VARCHAR2",
    "VARYINGCHARACTER",
];
pub(crate) const TIMESTAMP_TYPE_NAMES: &[&str] =
    &["TIMESTAMP", "TIMESTAMPLTZ", "TIMESTAMPNTZ", "TIMESTAMPTZ"];
pub(crate) const TIMESTAMP_TYPE_TOKEN: &str = "TIMESTAMP";
pub(crate) const BIGNUMERIC_TYPE_NAME: &str = "BIGNUMERIC";
pub(crate) const CUSTOM_NORMALIZATION_TYPE_NAMES: &[&str] = &["BIGNUMERIC", "FLOAT64", "INT64"];
pub(crate) const FLOAT_WIRE_TYPE_NAME: &str = "FLOAT64";
pub(crate) const INTEGER_PARSE_TYPE_NAMES: &[&str] = &["BIGINT", "INT"];
pub(crate) const DEFAULT_TEXT_LENGTH: i64 = 16_777_216;
pub(crate) const INTEGER_PRECISION: i64 = 38;
pub(crate) const INTEGER_SCALE: i64 = 0;
pub(crate) const NORMALIZED_LTZ_INPUT_TYPE_NAME: &str = "TIMESTAMPLTZ";
pub(crate) const NORMALIZED_NTZ_INPUT_TYPE_NAMES: &[&str] = &["TIMESTAMP", "TIMESTAMPNTZ"];
pub(crate) const NORMALIZED_TZ_INPUT_TYPE_NAME: &str = "TIMESTAMPTZ";
pub(crate) const TEXT_TYPE_NAME: &str = "TEXT";
pub(crate) const UNBOUNDED_TEXT_TYPE_NAMES: &[&str] = &["STRING", "TEXT", "VARCHAR"];
/// Text types spelled `VARCHAR` when they carry a length.
pub(crate) const SIZED_TEXT_TYPE_NAMES: &[&str] = &["STRING", "TEXT"];
pub(crate) const VARCHAR_TYPE_NAME: &str = "VARCHAR";
/// BigQuery's one spelling of every variable-length text type.
pub(crate) const BIGQUERY_STRING_TYPE_NAME: &str = "STRING";
/// Type tags whose type name drops the word separator.
pub(crate) const TYPE_TAG_ALIASES: &[(&str, &str)] = &[
    ("BIG_INT", "BIGINT"),
    ("SMALL_INT", "SMALLINT"),
    ("TEXT_WITH_LENGTH", "TEXT"),
    ("TINY_INT", "TINYINT"),
    ("VAR_CHAR", "VARCHAR"),
];
/// Python's `str(0)`, the only integer text Python treats as false.
pub(crate) const ZERO_TEXT: &str = "0";
/// Snowflake time and timestamp types, word separators removed, whose precision metadata omits.
pub(crate) const SNOWFLAKE_PRECISION_TEMPORAL_TYPES: &[&str] =
    &["TIME", "TIMESTAMPLTZ", "TIMESTAMPNTZ", "TIMESTAMPTZ"];
/// The character that opens a type's parameter list.
pub(crate) const TYPE_PARAMETERS_OPEN: char = '(';
/// The word separator in Snowflake type names such as `TIMESTAMP_TZ`.
pub(crate) const TYPE_WORD_SEPARATOR: char = '_';
/// The character that closes a type's parameter list.
pub(crate) const TYPE_PARAMETERS_CLOSE: char = ')';
