use crate::analysis_route::_helpers::analysis::located_gap::located;
use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::main::native_gap::native_gap;
use crate::analysis_route::main::skipped_analysis::skipped_analysis;
use crate::analysis_route::models::{
    AnalysisRoute, GapPosition, GapSite, LocatedGap, ParserGap, SnowflakeDialect, TsqlDialect,
};
use crate::analysis_route::tests::test_types::{
    NativeGapTestCase, PivotlessDialect, RouteTestCase, SkippedAnalysisTestCase,
    SyntaxTokenTestCase, TsqlParseTestCase, TsqlTypeTestCase,
};
use crate::analysis_route::types::NativeDialect;
use crate::assembly::analysis_session::main::native_dialect::native_dialect;
use crate::assembly::project::models::SyntaxCheck;
use crate::compiled_project::models::TextPosition;
use crate::type_system::models::TypeFamily;

#[test]
fn given_a_dialect_when_routing_analysis_then_a_native_module_or_nothing_analyses_it() {
    let test_cases = [
        RouteTestCase {
            description: "postgres",
            dialect: Some("postgres"),
            expected_module: Some("postgres"),
        },
        RouteTestCase {
            description: "postgresql, the name compile assembly gives postgres",
            dialect: Some("postgresql"),
            expected_module: Some("postgres"),
        },
        RouteTestCase {
            description: "motherduck, an alias of duckdb",
            dialect: Some("motherduck"),
            expected_module: Some("duckdb"),
        },
        RouteTestCase {
            description: "sqlserver, an alias of tsql",
            dialect: Some("sqlserver"),
            expected_module: Some("tsql"),
        },
        RouteTestCase {
            description: "snowflake",
            dialect: Some("snowflake"),
            expected_module: Some("snowflake"),
        },
        RouteTestCase {
            description: "duckdb",
            dialect: Some("duckdb"),
            expected_module: Some("duckdb"),
        },
        RouteTestCase {
            description: "sqlite",
            dialect: Some("sqlite"),
            expected_module: Some("sqlite"),
        },
        RouteTestCase {
            description: "bigquery",
            dialect: Some("bigquery"),
            expected_module: Some("bigquery"),
        },
        RouteTestCase {
            description: "databricks, read by SQLBabel's Databricks SQL parser",
            dialect: Some("databricks"),
            expected_module: Some("databricks"),
        },
        RouteTestCase {
            description: "clickhouse",
            dialect: Some("clickhouse"),
            expected_module: Some("clickhouse"),
        },
        RouteTestCase {
            description: "tsql",
            dialect: Some("tsql"),
            expected_module: Some("tsql"),
        },
        RouteTestCase {
            description: "a dialect no native module reads, such as a custom adapter's",
            dialect: Some("trino"),
            expected_module: None,
        },
        RouteTestCase {
            description: "no analysis dialect",
            dialect: None,
            expected_module: None,
        },
    ];
    for test_case in test_cases {
        let assembled: Option<&str> = native_dialect(test_case.dialect);
        let routes: [AnalysisRoute; 2] =
            [analysis_route(test_case.dialect), analysis_route(assembled)];
        for route in routes {
            assert!(
                matches!(
                    (route, test_case.expected_module),
                    (AnalysisRoute::Native(module), Some(name)) if module.name() == name
                ) || matches!(
                    (route, test_case.expected_module),
                    (AnalysisRoute::Unavailable, None)
                ),
                "{}",
                test_case.description
            );
        }
    }
}

#[test]
fn given_model_sql_when_probing_the_native_parser_then_its_gap_is_located_after_placeholders() {
    let test_cases = [
        NativeGapTestCase {
            description: "SQL the parser reads whole has no gap",
            sql: "SELECT 1 AS a",
            placeholders: &[],
            expected_gap: None,
        },
        NativeGapTestCase {
            description: "a placeholder is filled before the parser reads the SQL",
            sql: "SELECT * FROM t WHERE region = @@@region",
            placeholders: &[("region", "'eu'")],
            expected_gap: None,
        },
        NativeGapTestCase {
            description: "a UDF call's stub is spelled as the dialect accepts it",
            sql: "SELECT __udf(\"scaled_amount\")(amount, 2) AS scaled FROM t",
            placeholders: &[],
            expected_gap: None,
        },
        NativeGapTestCase {
            description: "cursor bounds are stubs spelled as the dialect accepts them",
            sql: "SELECT * FROM t WHERE at >= __cursor_start() AND at < __cursor_end( )",
            placeholders: &[],
            expected_gap: None,
        },
        NativeGapTestCase {
            description: "a quoted hook parameter becomes the string literal it is filled with",
            sql: "SELECT @'relation' AS refreshed_relation, @'label' AS refresh_label",
            placeholders: &[],
            expected_gap: None,
        },
        NativeGapTestCase {
            description: "the gap's line and column count from 1, in characters",
            sql: "SELECT 'é' AS a\nFROM t\n  PIVOT (sum(x) FOR y IN (1))",
            placeholders: &[],
            expected_gap: Some(LocatedGap {
                construct: "PIVOT".to_owned(),
                message: "PIVOT".to_owned(),
                line: 3,
                column: 3,
                syntax: false,
                source_offset: Some(25),
                token: None,
            }),
        },
        NativeGapTestCase {
            description: "a stub respelt before the gap keeps its offset in the checked SQL",
            sql: "SELECT __cursor_start() AS a FROM t PIVOT (sum(x) FOR y IN (1))",
            placeholders: &[],
            expected_gap: Some(LocatedGap {
                construct: "PIVOT".to_owned(),
                message: "PIVOT".to_owned(),
                line: 1,
                column: 46,
                syntax: false,
                source_offset: Some(36),
                token: None,
            }),
        },
        NativeGapTestCase {
            description: "text changed on both sides of the gap leaves it only in the analysed SQL",
            sql: "SELECT __cursor_start() AS a FROM t PIVOT (sum(x) FOR y IN (@@@n))",
            placeholders: &[("n", "1")],
            expected_gap: Some(LocatedGap {
                construct: "PIVOT".to_owned(),
                message: "PIVOT".to_owned(),
                line: 1,
                column: 46,
                syntax: false,
                source_offset: None,
                token: None,
            }),
        },
    ];
    for test_case in test_cases {
        let check = SyntaxCheck {
            sql: test_case.sql.to_owned(),
            placeholders: test_case
                .placeholders
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
        };
        assert_eq!(
            native_gap(&PivotlessDialect, &check, &Default::default()),
            Ok(test_case.expected_gap),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_multibyte_snowflake_text_when_probing_then_the_gap_column_counts_characters() {
    let unexpected_eq = |column: usize, source_offset: usize| LocatedGap {
        construct: "Unexpected token: Eq".to_owned(),
        message: "Unexpected token: Eq".to_owned(),
        line: 1,
        column,
        syntax: false,
        source_offset: Some(source_offset),
        token: None,
    };
    let test_cases = [
        NativeGapTestCase {
            description: "ASCII text before the error",
            sql: "SELECT 'grosse' AS label FROM orders WHERE row_key = = 1",
            placeholders: &[],
            expected_gap: Some(unexpected_eq(54, 53)),
        },
        NativeGapTestCase {
            description: "multibyte text before the error, one character shorter",
            sql: "SELECT 'größé' AS label FROM orders WHERE row_key = = 1",
            placeholders: &[],
            expected_gap: Some(unexpected_eq(53, 52)),
        },
    ];
    for test_case in test_cases {
        let check = SyntaxCheck {
            sql: test_case.sql.to_owned(),
            placeholders: Vec::new(),
        };
        assert_eq!(
            native_gap(&SnowflakeDialect, &check, &Default::default()),
            Ok(test_case.expected_gap),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_located_gap_when_skipping_analysis_then_p026_names_the_model_its_site_and_the_gap() {
    let test_cases = [
        SkippedAnalysisTestCase {
            description: "a query gap placed in the model file, with the parser's message",
            model: "orders",
            dialect: "postgres",
            gap: LocatedGap {
                construct: "syntax error".to_owned(),
                message: "syntax error at or near \"FROM\"".to_owned(),
                line: 1,
                column: 15,
                syntax: true,
                source_offset: Some(14),
                token: Some("FROM".to_owned()),
            },
            site: GapSite {
                label: None,
                path: "sql/models/orders.sql",
                position: GapPosition::File(TextPosition {
                    line: 5,
                    column: 18,
                }),
            },
            expected_code: "P001",
            expected_message: "SQL syntax error in model 'orders' (sql/models/orders.sql:5:18): \
                               the postgres parser stops at `FROM`: syntax error at or near \"FROM\"",
        },
        SkippedAnalysisTestCase {
            description: "a hook gap names the hook and is placed in its statement",
            model: "customer_totals",
            dialect: "duckdb",
            gap: LocatedGap {
                construct: "Syntax error at or near 'WHERE'".to_owned(),
                message: "Syntax error at or near 'WHERE'".to_owned(),
                line: 1,
                column: 13,
                syntax: true,
                source_offset: Some(12),
                token: Some("WHERE".to_owned()),
            },
            site: GapSite {
                label: Some("post_hooks[0] sql(\"record_refresh\")"),
                path: "sql/hooks/sql/record_refresh.sql",
                position: GapPosition::Statement(TextPosition {
                    line: 1,
                    column: 13,
                }),
            },
            expected_code: "P001",
            expected_message: "SQL syntax error in model 'customer_totals' post_hooks[0] \
                               sql(\"record_refresh\") (sql/hooks/sql/record_refresh.sql): the duckdb \
                               parser stops at `WHERE`, line 1, column 13 of its SQL: Syntax error \
                               at or near 'WHERE'",
        },
        SkippedAnalysisTestCase {
            description: "SQL that ends too soon names the end, placed in the analysed SQL",
            model: "orders",
            dialect: "duckdb",
            gap: LocatedGap {
                construct: "syntax error at end of input".to_owned(),
                message: "syntax error at end of input".to_owned(),
                line: 2,
                column: 9,
                syntax: true,
                source_offset: None,
                token: None,
            },
            site: GapSite {
                label: None,
                path: "sql/models/orders.sql",
                position: GapPosition::Analysed,
            },
            expected_code: "P001",
            expected_message: "SQL syntax error in model 'orders' (sql/models/orders.sql): the duckdb \
                               parser stops at the end of the SQL, line 2, column 9 of the analysed \
                               SQL: syntax error at end of input",
        },
        SkippedAnalysisTestCase {
            description: "a gap only the analysed SQL places says so",
            model: "orders_pivot",
            dialect: "postgres",
            gap: LocatedGap {
                construct: "PIVOT".to_owned(),
                message: "PIVOT".to_owned(),
                line: 3,
                column: 3,
                syntax: false,
                source_offset: None,
                token: None,
            },
            site: GapSite {
                label: None,
                path: "sql/models/orders_pivot.sql",
                position: GapPosition::Analysed,
            },
            expected_code: "P026",
            expected_message: "SQL analysis skipped for model 'orders_pivot' \
                               (sql/models/orders_pivot.sql): the postgres parser cannot read PIVOT at \
                               line 3, column 3 of the analysed SQL",
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            skipped_analysis(
                test_case.model,
                test_case.dialect,
                &test_case.gap,
                &test_case.site
            ),
            (
                test_case.expected_code,
                test_case.expected_message.to_owned()
            ),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_syntax_error_offset_when_locating_it_then_the_token_there_is_quoted() {
    let test_cases = [
        SyntaxTokenTestCase {
            description: "a word ends at the first character that cannot continue it",
            sql: "SELECT a FROM t WHERE AND b",
            offset: 22,
            expected_token: Some("AND"),
        },
        SyntaxTokenTestCase {
            description: "whitespace before the token is skipped",
            sql: "SELECT a FROM t WHERE   AND b",
            offset: 21,
            expected_token: Some("AND"),
        },
        SyntaxTokenTestCase {
            description: "a string literal is quoted through its closing quote",
            sql: "SELECT 'a b' 'c d' AS x",
            offset: 13,
            expected_token: Some("'c d'"),
        },
        SyntaxTokenTestCase {
            description: "an operator run is one token",
            sql: "SELECT a <> = b",
            offset: 12,
            expected_token: Some("="),
        },
        SyntaxTokenTestCase {
            description: "a two-character operator stays whole",
            sql: "SELECT a FROM t WHERE <> b",
            offset: 22,
            expected_token: Some("<>"),
        },
        SyntaxTokenTestCase {
            description: "other punctuation is one character",
            sql: "SELECT (1))",
            offset: 10,
            expected_token: Some(")"),
        },
        SyntaxTokenTestCase {
            description: "a word after multibyte text is cut at its byte offset",
            sql: "SELECT 'é' grösse",
            offset: 12,
            expected_token: Some("grösse"),
        },
        SyntaxTokenTestCase {
            description: "a long token is cut to forty characters",
            sql: "SELECT a_very_long_column_name_that_keeps_going_past_forty",
            offset: 7,
            expected_token: Some("a_very_long_column_name_that_keeps_going…"),
        },
        SyntaxTokenTestCase {
            description: "an error at the end of the SQL names no token",
            sql: "SELECT (1",
            offset: 9,
            expected_token: None,
        },
    ];
    for test_case in test_cases {
        let gap = ParserGap {
            construct: "syntax error".to_owned(),
            message: "syntax error".to_owned(),
            offset: test_case.offset,
            syntax: true,
        };
        assert_eq!(
            located(test_case.sql, gap, None).token.as_deref(),
            test_case.expected_token,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_tsql_model_sql_when_probing_its_parser_then_only_sql_it_reads_whole_has_no_gap() {
    let test_cases = [
        NativeGapTestCase {
            description: "a query SQL Server reads whole, placeholder filled",
            sql: "SELECT TOP (5) [id] AS a FROM dbo.t WHERE region = @@@region",
            placeholders: &[("region", "N'eu'")],
            expected_gap: None,
        },
        NativeGapTestCase {
            description: "a UDF call's stub reads as a schema-qualified call",
            sql: "SELECT __udf(\"scaled_amount\")(amount, 2) AS scaled FROM t",
            placeholders: &[],
            expected_gap: None,
        },
        NativeGapTestCase {
            description: "cursor bounds read as schema-qualified stub calls",
            sql: "SELECT * FROM t WHERE updated_at >= __cursor_start() AND updated_at < __cursor_end( )",
            placeholders: &[],
            expected_gap: None,
        },
        NativeGapTestCase {
            description: "a quote inside a bracket name does not hide a later cursor stub",
            sql: "SELECT [customer's name] AS n FROM t WHERE updated_at >= __cursor_start()",
            placeholders: &[],
            expected_gap: None,
        },
        NativeGapTestCase {
            description: "an escaped bracket keeps the name open past its quote, so the stub stays code",
            sql: "SELECT [it]]'s] AS n FROM t WHERE updated_at >= __cursor_start()",
            placeholders: &[],
            expected_gap: None,
        },
        NativeGapTestCase {
            description: "a line-comment opener inside a bracket name does not hide a later cursor stub",
            sql: "SELECT [x--y] AS n FROM t WHERE updated_at >= __cursor_start()",
            placeholders: &[],
            expected_gap: None,
        },
        NativeGapTestCase {
            description: "a block-comment opener inside a bracket name does not hide a later cursor stub",
            sql: "SELECT [x /* y] AS n FROM t WHERE updated_at >= __cursor_start()",
            placeholders: &[],
            expected_gap: None,
        },
        NativeGapTestCase {
            description: "an unknown one-part function stops the parser at its call, where SQL Server raises 195",
            sql: "SELECT id,\n  LENGTH(name) AS n FROM t",
            placeholders: &[],
            expected_gap: Some(LocatedGap {
                construct: "not a recognized built-in function name".to_owned(),
                message: "not a recognized built-in function name".to_owned(),
                line: 2,
                column: 9,
                syntax: true,
                source_offset: Some(19),
                token: Some("(".to_owned()),
            }),
        },
        NativeGapTestCase {
            description: "LIMIT reads as a table alias, so SQL Server stops at its count",
            sql: "SELECT id FROM t LIMIT 5",
            placeholders: &[],
            expected_gap: Some(LocatedGap {
                construct: "Incorrect syntax near '5'.".to_owned(),
                message: "Incorrect syntax near '5'.".to_owned(),
                line: 1,
                column: 24,
                syntax: true,
                source_offset: Some(23),
                token: Some("5".to_owned()),
            }),
        },
        NativeGapTestCase {
            description: "a second statement is not read whole",
            sql: "SELECT 1;\nSELECT 2",
            placeholders: &[],
            expected_gap: Some(LocatedGap {
                construct: "more than one statement".to_owned(),
                message: "more than one statement".to_owned(),
                line: 1,
                column: 1,
                syntax: false,
                source_offset: Some(0),
                token: None,
            }),
        },
    ];
    for test_case in test_cases {
        let check = SyntaxCheck {
            sql: test_case.sql.to_owned(),
            placeholders: test_case
                .placeholders
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
        };
        assert_eq!(
            native_gap(&TsqlDialect, &check, &Default::default()),
            Ok(test_case.expected_gap),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_tsql_parser_errors_when_parsing_then_syntax_errors_are_told_from_gaps() {
    let test_cases = [
        TsqlParseTestCase {
            description: "an unknown one-part function is a syntax error at its name's end, as SQL Server's 195",
            sql: "SELECT LENGTH(name) FROM t",
            expected_parse: Err((true, 13)),
        },
        TsqlParseTestCase {
            description: "two statements parse whole with no gap",
            sql: "SELECT 1; SELECT 2",
            expected_parse: Ok((2, 0)),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            TsqlDialect
                .parse(test_case.sql)
                .map(|parsed| (parsed.statements.len(), parsed.gaps.len()))
                .map_err(|gap| (gap.syntax, gap.offset)),
            test_case.expected_parse,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_tsql_type_spellings_when_normalizing_then_they_take_polyglots_canonical_names() {
    let test_cases = [
        TsqlTypeTestCase {
            description: "a built-in integer",
            spelling: "int",
            expected_type: Some(("INTEGER", TypeFamily::Integer)),
        },
        TsqlTypeTestCase {
            description: "numeric with precision and scale",
            spelling: "numeric(12, 2)",
            expected_type: Some(("DECIMAL(12,2)", TypeFamily::Decimal)),
        },
        TsqlTypeTestCase {
            description: "bare dec",
            spelling: "dec",
            expected_type: Some(("DEC", TypeFamily::Decimal)),
        },
        TsqlTypeTestCase {
            description: "float with a mantissa width",
            spelling: "FLOAT(24)",
            expected_type: Some(("FLOAT(24)", TypeFamily::Float)),
        },
        TsqlTypeTestCase {
            description: "double precision",
            spelling: "DOUBLE PRECISION",
            expected_type: Some(("FLOAT", TypeFamily::Float)),
        },
        TsqlTypeTestCase {
            description: "SQLBuild's logical double",
            spelling: "DOUBLE",
            expected_type: Some(("FLOAT", TypeFamily::Float)),
        },
        TsqlTypeTestCase {
            description: "SQLBuild's logical boolean",
            spelling: "BOOLEAN",
            expected_type: Some(("BIT", TypeFamily::Boolean)),
        },
        TsqlTypeTestCase {
            description: "SQLBuild's logical timestamp",
            spelling: "TIMESTAMP",
            expected_type: Some(("DATETIME2", TypeFamily::Timestamp)),
        },
        TsqlTypeTestCase {
            description: "ntext",
            spelling: "NTEXT",
            expected_type: Some(("VARCHAR(MAX)", TypeFamily::String)),
        },
        TsqlTypeTestCase {
            description: "national character varying",
            spelling: "national character varying(10)",
            expected_type: Some(("VARCHAR(10)", TypeFamily::String)),
        },
        TsqlTypeTestCase {
            description: "nvarchar(max)",
            spelling: "nvarchar(max)",
            expected_type: Some(("NVARCHAR(MAX)", TypeFamily::String)),
        },
        TsqlTypeTestCase {
            description: "datetime2 with a precision",
            spelling: "datetime2(3)",
            expected_type: Some(("DATETIME2(3)", TypeFamily::Datetime)),
        },
        TsqlTypeTestCase {
            description: "rowversion",
            spelling: "rowversion",
            expected_type: Some(("ROWVERSION", TypeFamily::Other)),
        },
        TsqlTypeTestCase {
            description: "a user-defined alias type is unknown",
            spelling: "dbo.money_code",
            expected_type: None,
        },
        TsqlTypeTestCase {
            description: "another dialect's type is unknown",
            spelling: "INT64",
            expected_type: None,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            TsqlDialect
                .normalize_type(test_case.spelling)
                .as_ref()
                .map(|normalized| (normalized.normalized_name.as_str(), normalized.family)),
            test_case.expected_type,
            "{}",
            test_case.description
        );
    }
}
