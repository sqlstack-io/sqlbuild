use crate::sql_values::errors::SqlValueFailure;
use crate::sql_values::main::normalize_sql_value::normalize_sql_value;
use crate::sql_values::models::{RawSqlValue, SqlValueLimits};
use crate::sql_values::tests::helpers::integer_type;
use crate::sql_values::tests::test_types::NormalizeTestCase;
use sqlbuild_core::models::SqlValue;

#[test]
fn given_authored_values_when_normalizing_then_python_canonical_values_and_errors_match() {
    let test_cases = [
        NormalizeTestCase {
            description: "a set is deduplicated by identity and ordered by its repr",
            raw: RawSqlValue::Set(vec![RawSqlValue::Int(2), RawSqlValue::Int(10)]),
            explicit_type: None,
            expected_value: Ok(SqlValue::Set {
                element_type: integer_type(),
                values: vec![SqlValue::Integer(10), SqlValue::Integer(2)],
            }),
        },
        NormalizeTestCase {
            description: "a duplicate set value names its payload repr",
            raw: RawSqlValue::Set(vec![
                RawSqlValue::Str("GB".to_owned()),
                RawSqlValue::Str("GB".to_owned()),
            ]),
            explicit_type: None,
            expected_value: Err(SqlValueFailure::Invalid(
                "constant 'x' contains duplicate set value 'GB' at [1]".to_owned(),
            )),
        },
        NormalizeTestCase {
            description: "a quoted decimal keeps its exponent",
            raw: RawSqlValue::Str(" 2.4700 ".to_owned()),
            explicit_type: Some("decimal"),
            expected_value: Ok(SqlValue::Decimal("2.4700".to_owned())),
        },
        NormalizeTestCase {
            description: "a date keeps its calendar day",
            raw: RawSqlValue::Str("2024-02-29".to_owned()),
            explicit_type: Some("date"),
            expected_value: Ok(SqlValue::Date("2024-02-29".to_owned())),
        },
        NormalizeTestCase {
            description: "a date that isn't on the calendar is refused",
            raw: RawSqlValue::Str("2023-02-29".to_owned()),
            explicit_type: Some("date"),
            expected_value: Err(SqlValueFailure::Invalid(
                "constant 'x' is not a calendar date: '2023-02-29'".to_owned(),
            )),
        },
        NormalizeTestCase {
            description: "a date with a time points to timestamp",
            raw: RawSqlValue::Str("2025-01-01 09:30".to_owned()),
            explicit_type: Some("date"),
            expected_value: Err(SqlValueFailure::Invalid(
                "constant 'x' has a time; a date constant holds only YYYY-MM-DD, so use type timestamp for '2025-01-01 09:30'".to_owned(),
            )),
        },
        NormalizeTestCase {
            description: "a timestamp fills in its seconds",
            raw: RawSqlValue::Str("2025-01-01T09:30".to_owned()),
            explicit_type: Some("timestamp"),
            expected_value: Ok(SqlValue::Timestamp("2025-01-01 09:30:00".to_owned())),
        },
        NormalizeTestCase {
            description: "a timestamp keeps its fraction",
            raw: RawSqlValue::Str("2025-01-01 09:30:05.250".to_owned()),
            explicit_type: Some("timestamp"),
            expected_value: Ok(SqlValue::Timestamp("2025-01-01 09:30:05.250".to_owned())),
        },
        NormalizeTestCase {
            description: "a timestamp with an offset points to timestamptz",
            raw: RawSqlValue::Str("2025-01-01 09:30:00+02:00".to_owned()),
            explicit_type: Some("timestamp"),
            expected_value: Err(SqlValueFailure::Invalid(
                "constant 'x' has a UTC offset, which a timestamp constant would drop; use type timestamptz for '2025-01-01 09:30:00+02:00'".to_owned(),
            )),
        },
        NormalizeTestCase {
            description: "a timestamptz keeps its offset",
            raw: RawSqlValue::Str("2025-01-01 09:30:00-05:00".to_owned()),
            explicit_type: Some("timestamptz"),
            expected_value: Ok(SqlValue::TimestampTz("2025-01-01 09:30:00-05:00".to_owned())),
        },
        NormalizeTestCase {
            description: "a timestamptz reads Z as UTC",
            raw: RawSqlValue::Str("2025-01-01T09:30:00Z".to_owned()),
            explicit_type: Some("timestamptz"),
            expected_value: Ok(SqlValue::TimestampTz("2025-01-01 09:30:00+00:00".to_owned())),
        },
        NormalizeTestCase {
            description: "a timestamptz reads an offset after a space as the warehouse writes it",
            raw: RawSqlValue::Str("2025-02-01 00:00:00 +0530".to_owned()),
            explicit_type: Some("timestamptz"),
            expected_value: Ok(SqlValue::TimestampTz("2025-02-01 00:00:00+05:30".to_owned())),
        },
        NormalizeTestCase {
            description: "a timestamptz reads an hours-only offset",
            raw: RawSqlValue::Str("2025-02-01T00:00-03".to_owned()),
            explicit_type: Some("timestamptz"),
            expected_value: Ok(SqlValue::TimestampTz("2025-02-01 00:00:00-03:00".to_owned())),
        },
        NormalizeTestCase {
            description: "an offset without a time is not a timestamptz",
            raw: RawSqlValue::Str("2025-02-01+02:00".to_owned()),
            explicit_type: Some("timestamptz"),
            expected_value: Err(SqlValueFailure::Invalid(
                "constant 'x' is not an ISO timestamptz such as \"2025-01-01 09:30:00+00:00\"".to_owned(),
            )),
        },
        NormalizeTestCase {
            description: "a timestamptz without an offset is refused",
            raw: RawSqlValue::Str("2025-01-01 09:30:00".to_owned()),
            explicit_type: Some("timestamptz"),
            expected_value: Err(SqlValueFailure::Invalid(
                "constant 'x' has no UTC offset; a timestamptz constant needs Z or +HH:MM, such as \"2025-01-01 09:30:00+00:00\"".to_owned(),
            )),
        },
        NormalizeTestCase {
            description: "an hour past 23 is refused",
            raw: RawSqlValue::Str("2025-01-01 24:00".to_owned()),
            explicit_type: Some("timestamp"),
            expected_value: Err(SqlValueFailure::Invalid(
                "constant 'x' is not a valid date and time: '2025-01-01 24:00'".to_owned(),
            )),
        },
        NormalizeTestCase {
            description: "a 60th second is refused, as Python and the warehouses refuse it",
            raw: RawSqlValue::Str("2025-01-01 09:30:60".to_owned()),
            explicit_type: Some("timestamp"),
            expected_value: Err(SqlValueFailure::Invalid(
                "constant 'x' is not a valid date and time: '2025-01-01 09:30:60'".to_owned(),
            )),
        },
        NormalizeTestCase {
            description: "an offset written in non-ASCII digits is not ISO text",
            raw: RawSqlValue::Str("2025-01-01 09:30:00+\u{966}\u{96b}".to_owned()),
            explicit_type: Some("timestamptz"),
            expected_value: Err(SqlValueFailure::Invalid(
                "constant 'x' is not an ISO timestamptz such as \"2025-01-01 09:30:00+00:00\"".to_owned(),
            )),
        },
        NormalizeTestCase {
            description: "a non-finite float is rejected with its repr",
            raw: RawSqlValue::Float(f64::INFINITY),
            explicit_type: None,
            expected_value: Err(SqlValueFailure::Invalid(
                "constant 'x' float must be finite; received inf".to_owned(),
            )),
        },
        NormalizeTestCase {
            description: "a set of decimals beyond Emax overflows like Decimal.normalize",
            raw: RawSqlValue::Set(vec![RawSqlValue::Decimal("1E+1000000".to_owned())]),
            explicit_type: None,
            expected_value: Err(SqlValueFailure::DecimalOverflow),
        },
    ];

    for test_case in test_cases {
        let normalized = normalize_sql_value(
            &test_case.raw,
            "constant 'x'",
            test_case.explicit_type,
            SqlValueLimits::default(),
        );

        assert_eq!(
            normalized, test_case.expected_value,
            "{}",
            test_case.description
        );
    }
}
