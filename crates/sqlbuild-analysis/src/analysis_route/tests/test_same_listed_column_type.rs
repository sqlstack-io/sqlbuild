use crate::analysis_route::main::same_listed_column_type::same_listed_column_type;
use crate::analysis_route::tests::test_types::DialectTypeMatchTestCase;

#[test]
fn given_a_catalog_listing_without_timestamp_precision_when_comparing_then_only_the_precision_is_unknown()
 {
    let test_cases = [
        DialectTypeMatchTestCase {
            description: "a Snowflake TIMESTAMP_NTZ(3) is the TIMESTAMP_NTZ the catalog lists",
            dialect: "snowflake",
            declared: "TIMESTAMP_NTZ(3)",
            listed: "TIMESTAMP_NTZ",
            expected_same_type: true,
        },
        DialectTypeMatchTestCase {
            description: "a Snowflake TIMESTAMP_TZ(3) is not a listed TIMESTAMP_NTZ",
            dialect: "snowflake",
            declared: "TIMESTAMP_TZ(3)",
            listed: "TIMESTAMP_NTZ",
            expected_same_type: false,
        },
        DialectTypeMatchTestCase {
            description: "a listing that states another precision still differs",
            dialect: "snowflake",
            declared: "TIMESTAMP_NTZ(3)",
            listed: "TIMESTAMP_NTZ(9)",
            expected_same_type: false,
        },
        DialectTypeMatchTestCase {
            description: "a PostgreSQL timestamp(3) with time zone is the listed timestamp with time zone",
            dialect: "postgres",
            declared: "timestamp(3) with time zone",
            listed: "timestamp with time zone",
            expected_same_type: true,
        },
        DialectTypeMatchTestCase {
            description: "a listing without a text length is not leniency for VARCHAR",
            dialect: "snowflake",
            declared: "VARCHAR(10)",
            listed: "VARCHAR",
            expected_same_type: false,
        },
        DialectTypeMatchTestCase {
            description: "a listing without a decimal precision is not leniency for NUMBER",
            dialect: "snowflake",
            declared: "NUMBER(10,2)",
            listed: "NUMBER",
            expected_same_type: false,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            same_listed_column_type(
                Some(test_case.dialect),
                test_case.declared,
                test_case.listed
            ),
            test_case.expected_same_type,
            "{}",
            test_case.description
        );
    }
}
