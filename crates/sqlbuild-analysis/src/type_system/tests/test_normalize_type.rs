use crate::type_system::errors::TypeNormalizationError;
use crate::type_system::main::normalize_text_type::normalize_text_type;
use crate::type_system::main::normalize_type::normalize_type;
use crate::type_system::models::TypeFamily;
use crate::type_system::tests::helpers::normalization_text;
use crate::type_system::tests::test_types::{
    BracketDepthTestCase, NormalizeTypeTestCase, TextFamilyTestCase,
};

#[test]
fn given_type_strings_when_normalizing_then_python_normalization_is_returned() {
    let test_cases = [
        NormalizeTypeTestCase {
            description: "integer aliases keep their spelling outside Snowflake and BigQuery",
            type_sql: "integer",
            dialect: "duckdb",
            expected_normalization: Ok("INT | integer | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "BigQuery integers are INT64",
            type_sql: "INT",
            dialect: "bigquery",
            expected_normalization: Ok("INT64 | integer | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "Snowflake integers are DECIMAL(38,0)",
            type_sql: "BIGINT",
            dialect: "snowflake",
            expected_normalization: Ok("DECIMAL(38,0) | decimal | 38 | 0 | - | -"),
        },
        NormalizeTypeTestCase {
            description: "Snowflake NUMBER is a custom type rewritten to DECIMAL",
            type_sql: "NUMBER(12, 2)",
            dialect: "snowflake",
            expected_normalization: Ok("DECIMAL(12,2) | decimal | 12 | 2 | - | -"),
        },
        NormalizeTypeTestCase {
            description: "Snowflake NUMBER without precision takes the integer default",
            type_sql: "NUMBER",
            dialect: "snowflake",
            expected_normalization: Ok("DECIMAL(38,0) | decimal | 38 | 0 | - | -"),
        },
        NormalizeTypeTestCase {
            description: "Snowflake unbounded text takes the default length",
            type_sql: "TEXT",
            dialect: "snowflake",
            expected_normalization: Ok("VARCHAR(16777216) | string | - | - | 16777216 | -"),
        },
        NormalizeTypeTestCase {
            description: "a sized TEXT is a VARCHAR of that length",
            type_sql: "TEXT(5)",
            dialect: "duckdb",
            expected_normalization: Ok("VARCHAR(5) | string | - | - | 5 | -"),
        },
        NormalizeTypeTestCase {
            description: "a sized STRING is a VARCHAR of that length on Snowflake",
            type_sql: "STRING(5)",
            dialect: "snowflake",
            expected_normalization: Ok("VARCHAR(5) | string | - | - | 5 | -"),
        },
        NormalizeTypeTestCase {
            description: "BigQuery spells every variable-length text type STRING",
            type_sql: "VARCHAR(5)",
            dialect: "bigquery",
            expected_normalization: Ok("STRING(5) | string | - | - | 5 | -"),
        },
        NormalizeTypeTestCase {
            description: "Snowflake timestamp aliases",
            type_sql: "TIMESTAMP_NTZ",
            dialect: "snowflake",
            expected_normalization: Ok("TIMESTAMP_NTZ | timestamp | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "decimal precision and scale",
            type_sql: "decimal(10, 2)",
            dialect: "duckdb",
            expected_normalization: Ok("DECIMAL(10,2) | decimal | 10 | 2 | - | -"),
        },
        NormalizeTypeTestCase {
            description: "nested types are other",
            type_sql: "ARRAY<STRUCT<a INT>>",
            dialect: "bigquery",
            expected_normalization: Ok("ARRAY<STRUCT<AINT64>> | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "a BigQuery RANGE keeps its element type",
            type_sql: "RANGE<TIMESTAMP>",
            dialect: "bigquery",
            expected_normalization: Ok("RANGE<TIMESTAMP> | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "a RANGE nested in a STRUCT keeps its element type",
            type_sql: "STRUCT<r RANGE<DATE>>",
            dialect: "bigquery",
            expected_normalization: Ok("STRUCT<RRANGE<DATE>> | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "a parse failure falls back to the text and reports the error",
            type_sql: "order status",
            dialect: "generic",
            expected_normalization: Ok(
                "ORDERSTATUS | other | - | - | - | unexpected 'status' after the type",
            ),
        },
        NormalizeTypeTestCase {
            description: "MotherDuck reads and spells types as DuckDB",
            type_sql: "STRUCT(a INT, b VARCHAR(10))[]",
            dialect: "motherduck",
            expected_normalization: Ok("STRUCT(AINT,BTEXT(10))[] | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "a ClickHouse nested type argument, as cursor types arrive upper-cased",
            type_sql: "NULLABLE(DATETIME64(3))",
            dialect: "clickhouse",
            expected_normalization: Ok("NULLABLE(DATETIME64(3)) | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "a ClickHouse enum member and its value",
            type_sql: "ENUM8('a' = 1, 'it''s' = -2)",
            dialect: "clickhouse",
            expected_normalization: Ok("ENUM8('A'=1,'IT''S'=-2) | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "a ClickHouse named tuple field",
            type_sql: "TUPLE(a INT64, b LOWCARDINALITY(NULLABLE(STRING)))",
            dialect: "clickhouse",
            expected_normalization: Ok(
                "TUPLE(AINT64,BLOWCARDINALITY(NULLABLE(STRING))) | other | - | - | - | -",
            ),
        },
        NormalizeTypeTestCase {
            description: "ClickHouse respells an alias inside Nullable as the bare alias",
            type_sql: "NULLABLE(INT)",
            dialect: "clickhouse",
            expected_normalization: Ok("NULLABLE(INT32) | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "ClickHouse respells a Nullable alias inside an array",
            type_sql: "ARRAY(NULLABLE(INT))",
            dialect: "clickhouse",
            expected_normalization: Ok("ARRAY(NULLABLE(INT32)) | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "ClickHouse respells a Nullable timestamp",
            type_sql: "NULLABLE(TIMESTAMP)",
            dialect: "clickhouse",
            expected_normalization: Ok("NULLABLE(DATETIME) | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "ClickHouse respells a Nullable boolean",
            type_sql: "NULLABLE(BOOLEAN)",
            dialect: "clickhouse",
            expected_normalization: Ok("NULLABLE(BOOL) | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "ClickHouse reads a sized BINARY as FixedString",
            type_sql: "BINARY(5)",
            dialect: "clickhouse",
            expected_normalization: Ok("FIXEDSTRING(5) | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "ClickHouse refuses a BINARY without a length",
            type_sql: "BINARY",
            dialect: "clickhouse",
            expected_normalization: Ok(
                "BINARY | other | - | - | - | ClickHouse's BINARY needs a length",
            ),
        },
        NormalizeTypeTestCase {
            description: "ClickHouse refuses a Nullable inside a Nullable",
            type_sql: "NULLABLE(NULLABLE(INT))",
            dialect: "clickhouse",
            expected_normalization: Ok(
                "NULLABLE(NULLABLE(INT)) | other | - | - | - | Nullable cannot wrap the nullable type",
            ),
        },
        NormalizeTypeTestCase {
            description: "ClickHouse reads a bare alias with its Polyglot nullable spelling",
            type_sql: "INT",
            dialect: "clickhouse",
            expected_normalization: Ok("NULLABLE(INT32) | integer | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "an enum member outside ClickHouse falls back to the text",
            type_sql: "ENUM8('a' = 1)",
            dialect: "tsql",
            expected_normalization: Ok(
                "ENUM8('A'=1) | other | - | - | - | unexpected character '''",
            ),
        },
        NormalizeTypeTestCase {
            description: "a dialect no SQLBuild adapter ships raises Python's error",
            type_sql: "INT",
            dialect: "mysql",
            expected_normalization: Err("Unknown dialect: mysql"),
        },
        NormalizeTypeTestCase {
            description: "non-ASCII text upper-cases with Python's Unicode mapping",
            type_sql: "stra\u{df}e",
            dialect: "generic",
            expected_normalization: Ok("STRASSE | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "a parameter beyond i64 keeps Python's integer",
            type_sql: "DECIMAL(99999999999999999999, 2)",
            dialect: "duckdb",
            expected_normalization: Ok(
                "DECIMAL(99999999999999999999,2) | decimal | 99999999999999999999 | 2 | - | \
                 Parse(Parse { message: \"Invalid number: 99999999999999999999\", line: 1, \
                 column: 50, start: 48, end: 49 })",
            ),
        },
        NormalizeTypeTestCase {
            description: "Unicode decimal digits are Python integers",
            type_sql: "VARCHAR(\u{663})",
            dialect: "snowflake",
            expected_normalization: Ok(
                "VARCHAR(3) | string | - | - | 3 | Parse(Parse { message: \"Expected number\", \
                 line: 1, column: 30, start: 28, end: 29 })",
            ),
        },
        NormalizeTypeTestCase {
            description: "a quoted Snowflake type with arguments its reader refuses drops its quotes",
            type_sql: " \"quoted\"(+5)\t",
            dialect: "snowflake",
            expected_normalization: Ok("QUOTED(+5) | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "a quoted Snowflake type with arguments its reader refuses drops its quotes",
            type_sql: "\"quoted\"(-1)\n",
            dialect: "snowflake",
            expected_normalization: Ok("QUOTED(-1) | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "a quoted Snowflake type with arguments its reader refuses drops its quotes",
            type_sql: "MAP(\tVARCHAR(MAX),  \n\"quoted\"(+5)\n)[]",
            dialect: "snowflake",
            expected_normalization: Ok(
                "ARRAY(MAP(VARCHAR(MAX),QUOTED(+5))) | other | - | - | - | -",
            ),
        },
        NormalizeTypeTestCase {
            description: "a quoted Snowflake type with arguments its reader refuses drops its quotes",
            type_sql: "ARRAY<\"Mixed  Case\"(1_000)\n>",
            dialect: "snowflake",
            expected_normalization: Ok("ARRAY(MIXEDCASE(1_000)) | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "a quoted Snowflake type with arguments its reader refuses drops its quotes",
            type_sql: "MAP( \"Mixed  Case\"(10,  2), ARRAY< float64(+5)\n>)",
            dialect: "snowflake",
            expected_normalization: Ok(
                "MAP(MIXEDCASE(10,2),ARRAY(FLOAT64(+5))) | other | - | - | - | -",
            ),
        },
        NormalizeTypeTestCase {
            description: "a quoted Snowflake type with arguments its reader refuses drops its quotes",
            type_sql: "\t\"Mixed  Case\"(1_000)\n",
            dialect: "snowflake",
            expected_normalization: Ok("MIXEDCASE(1_000) | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "a quoted Snowflake type with arguments its reader refuses drops its quotes",
            type_sql: "\"Mixed Case\"(+5)\n[]",
            dialect: "snowflake",
            expected_normalization: Ok("ARRAY(MIXEDCASE(+5)) | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "a quoted Snowflake type with arguments its reader refuses drops its quotes",
            type_sql: " \"quoted\"(-1) \n",
            dialect: "snowflake",
            expected_normalization: Ok("QUOTED(-1) | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "a bare quoted Snowflake type keeps its quotes beside one its reader refuses",
            type_sql: "MAP(\"y\"(+5), \"x\")",
            dialect: "snowflake",
            expected_normalization: Ok("MAP(Y(+5),\"X\") | other | - | - | - | -"),
        },
        NormalizeTypeTestCase {
            description: "a quoted Snowflake type's quoted arguments lose their quotes",
            type_sql: "MAP(\"t\"(\"a\"), \"y\"(+5))",
            dialect: "snowflake",
            expected_normalization: Ok("MAP(T(A),Y(+5)) | other | - | - | - | -"),
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            normalize_type(test_case.type_sql, test_case.dialect)
                .as_ref()
                .map(normalization_text)
                .map_err(TypeNormalizationError::message)
                .as_ref()
                .map(String::as_str)
                .map_err(String::as_str),
            test_case.expected_normalization,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_array_suffixes_when_normalizing_on_a_worker_stack_then_python_supported_depths_answer() {
    let test_cases = [
        BracketDepthTestCase {
            description: "at the old native bracket cap",
            depth: 32,
            expected_native: true,
        },
        BracketDepthTestCase {
            description: "one past the old native bracket cap",
            depth: 33,
            expected_native: true,
        },
        BracketDepthTestCase {
            description: "a depth the Python wheel also normalizes, within a debug-build worker stack",
            depth: 200,
            expected_native: true,
        },
    ];

    for test_case in test_cases {
        let type_sql: String = format!("INT{}", "[]".repeat(test_case.depth));
        let expected_name: String = type_sql.clone();
        let answered: bool = std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(move || {
                normalize_type(&type_sql, "duckdb").is_ok_and(|normalization| {
                    normalization.normalized.normalized_name == expected_name
                })
            })
            .expect("the test thread starts")
            .join()
            .expect("normalization does not overflow the stack");
        assert_eq!(
            answered, test_case.expected_native,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_complex_types_holding_a_timestamp_when_normalizing_text_then_the_top_level_type_decides() {
    let test_cases = [
        TextFamilyTestCase {
            description: "an array of timestamps is an array",
            type_sql: "ARRAY<TIMESTAMP>",
            expected_family: TypeFamily::Other,
        },
        TextFamilyTestCase {
            description: "a map of structs holding a timestamp is a map",
            type_sql: "MAP<STRING,STRUCT<a:INT,b:TIMESTAMP_NTZ>>",
            expected_family: TypeFamily::Other,
        },
        TextFamilyTestCase {
            description: "a struct holding a timestamp is a struct",
            type_sql: "STRUCT<t TIMESTAMP>",
            expected_family: TypeFamily::Other,
        },
        TextFamilyTestCase {
            description: "a bare timestamp is a timestamp",
            type_sql: "TIMESTAMP",
            expected_family: TypeFamily::Timestamp,
        },
        TextFamilyTestCase {
            description: "a timestamp with precision is a timestamp",
            type_sql: "TIMESTAMP(3)",
            expected_family: TypeFamily::Timestamp,
        },
        TextFamilyTestCase {
            description: "a zoned timestamp is a timestamp",
            type_sql: "TIMESTAMP WITH TIME ZONE",
            expected_family: TypeFamily::Timestamp,
        },
        TextFamilyTestCase {
            description: "Snowflake's NTZ alias is a timestamp",
            type_sql: "TIMESTAMP_NTZ",
            expected_family: TypeFamily::Timestamp,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            normalize_text_type(test_case.type_sql, None).family,
            test_case.expected_family,
            "{}",
            test_case.description
        );
    }
}
