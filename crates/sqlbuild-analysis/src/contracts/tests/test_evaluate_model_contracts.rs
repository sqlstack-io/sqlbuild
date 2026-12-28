use crate::contracts::main::evaluate_model_contracts::evaluate_model_contracts;
use crate::contracts::models::{ContractDiagnostic, ContractModel, ContractRequest};
use crate::contracts::tests::helpers::{
    declared, dynamic_model, inferred, model, outcome_lines, proof, schema, with_inferred,
};
use crate::contracts::tests::test_types::{
    CaseOnlyNameTestCase, CastingBuildTestCase, ContractTestCase, SharedTypesTestCase,
    SqlServerTextTestCase, UnknownDialectTestCase,
};

#[test]
fn given_model_contracts_when_evaluating_then_diagnostics_follow_python_order() {
    let test_cases = [
        ContractTestCase {
            description: "enforced contract without declared columns",
            implicit: true,
            model: model(Some("enforced"), None),
            expected_lines: &[
                "K006 error - model 'orders' has contract enforced but declares no columns",
            ],
        },
        ContractTestCase {
            description: "no contract, no schema",
            implicit: true,
            model: model(None, None),
            expected_lines: &[],
        },
        ContractTestCase {
            description: "explicit mode skips declared columns without type enforcement",
            implicit: false,
            model: with_inferred(
                model(
                    None,
                    Some(schema(vec![declared("missing", None, false)], false)),
                ),
                vec![inferred("order_id", None, false)],
            ),
            expected_lines: &[],
        },
        ContractTestCase {
            description: "enforced: extras first, then missing, nullability and type per column",
            implicit: true,
            model: with_inferred(
                model(
                    Some("enforced"),
                    Some(schema(
                        vec![
                            declared("order_id", Some("INTEGER"), true),
                            declared("missing", Some("INTEGER"), false),
                            declared("amount", Some("VARCHAR"), false),
                        ],
                        false,
                    )),
                ),
                vec![
                    inferred("order_id", Some("INTEGER"), true),
                    inferred("extra", None, false),
                    inferred("amount", Some("DOUBLE"), false),
                ],
            ),
            expected_lines: &[
                "K005 error output:extra column 'extra' is not declared in enforced contract for \
                 model 'orders'",
                "K004 error declared:0 column 'order_id' is declared non-null but may be nullable \
                 [order_id: output expression proven nullable]",
                "K001 error declared:1 enforced contract column 'missing' was not found in \
                 statically inferred output for model 'orders'",
                "K002 error declared:2 column 'amount' inferred as DOUBLE but declared type is \
                 VARCHAR [amount: inferred DOUBLE]",
            ],
        },
        ContractTestCase {
            description: "implicit mode: a mismatch is a warning and a star hides missing columns",
            implicit: true,
            model: {
                let mut starred = with_inferred(
                    model(
                        None,
                        Some(schema(
                            vec![
                                declared("missing", None, false),
                                declared("amount", Some("VARCHAR"), false),
                            ],
                            false,
                        )),
                    ),
                    vec![inferred("amount", Some("DOUBLE"), false)],
                );
                starred.fast_lineage_has_star = true;
                starred
            },
            expected_lines: &[
                "K002 warning declared:1 column 'amount' inferred as DOUBLE but declared type is \
                 VARCHAR [amount: inferred DOUBLE]",
            ],
        },
        ContractTestCase {
            description: "type enforcement warns about unproven types except unchecked outputs",
            implicit: false,
            model: {
                let mut enforced_types = with_inferred(
                    model(
                        None,
                        Some(schema(
                            vec![
                                declared("amount", Some("DOUBLE"), false),
                                declared("label", Some("VARCHAR"), false),
                            ],
                            true,
                        )),
                    ),
                    vec![
                        inferred("amount", None, false),
                        inferred("label", None, false),
                    ],
                );
                enforced_types.unchecked_output_columns = vec!["label".to_owned()];
                enforced_types
            },
            expected_lines: &[
                "K003 warning declared:0 column 'amount' type could not be proven against \
                 declared DOUBLE [amount: output expression with unproven type]",
            ],
        },
        ContractTestCase {
            description: "equal types under the dialect raise nothing",
            implicit: true,
            model: with_inferred(
                model(
                    Some("enforced"),
                    Some(schema(vec![declared("amount", Some("INT"), false)], false)),
                ),
                vec![inferred("amount", Some("INTEGER"), false)],
            ),
            expected_lines: &[],
        },
        ContractTestCase {
            description: "a non-ASCII type upper-cases with Python's Unicode mapping",
            implicit: true,
            model: with_inferred(
                model(
                    Some("enforced"),
                    Some(schema(vec![declared("amount", Some("TÉXT"), false)], false)),
                ),
                vec![inferred("amount", Some("VARCHAR"), false)],
            ),
            expected_lines: &[
                "K002 error declared:0 column 'amount' inferred as VARCHAR but declared type is \
                 T\u{c9}XT [amount: inferred VARCHAR]",
            ],
        },
        ContractTestCase {
            description: "an unproven dynamic contract without a reason",
            implicit: true,
            model: dynamic_model(&[("amount_*", "DOUBLE")], None),
            expected_lines: &[
                "K011 error - model 'orders' dynamic column contract is not proven: no compiler \
                 evidence",
            ],
        },
        ContractTestCase {
            description: "an unproven dynamic contract with its reason",
            implicit: true,
            model: dynamic_model(
                &[("amount_*", "DOUBLE")],
                Some(proof(false, Some("no pivot"), &[])),
            ),
            expected_lines: &[
                "K011 error - model 'orders' dynamic column contract is not proven: no pivot",
            ],
        },
        ContractTestCase {
            description: "proven families match case-insensitively and compare their types",
            implicit: true,
            model: dynamic_model(
                &[
                    ("Amount_*", "DOUBLE"),
                    ("count_*", "BIGINT"),
                    ("label_*", "VARCHAR"),
                ],
                Some(proof(
                    true,
                    None,
                    &[("amount_*", Some("DOUBLE")), ("COUNT_*", Some("VARCHAR"))],
                )),
            ),
            expected_lines: &[
                "K002 error - dynamic column family 'count_*' inferred as VARCHAR but declared \
                 type is BIGINT",
                "K003 warning - dynamic column family 'label_*' type could not be proven against \
                 declared VARCHAR",
            ],
        },
        ContractTestCase {
            description: "a family name outside ASCII matches case-insensitively",
            implicit: true,
            model: dynamic_model(
                &[("Straße_*", "DOUBLE")],
                Some(proof(true, None, &[("straße_*", Some("DOUBLE"))])),
            ),
            expected_lines: &[],
        },
    ];
    for test_case in test_cases {
        let request = ContractRequest {
            dialect: "duckdb".to_owned(),
            implicit_column_contracts: test_case.implicit,
            staged_promotion: true,
            models: vec![test_case.model],
        };
        let outcomes: Vec<Vec<ContractDiagnostic>> =
            evaluate_model_contracts(&request).expect("duckdb types normalize");
        assert_eq!(
            outcomes
                .iter()
                .flat_map(|diagnostics| outcome_lines(diagnostics))
                .collect::<Vec<_>>(),
            test_case.expected_lines,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_models_sharing_types_when_evaluating_together_then_each_matches_its_own_request() {
    let enforced = |declared_type: &str, inferred_type: &str| {
        with_inferred(
            model(
                Some("enforced"),
                Some(schema(
                    vec![declared("amount", Some(declared_type), false)],
                    false,
                )),
            ),
            vec![inferred("amount", Some(inferred_type), false)],
        )
    };
    let test_cases = [SharedTypesTestCase {
        description: "repeated equal, mismatched and non-ASCII types",
        models: vec![
            enforced("INT", "INTEGER"),
            enforced("INT", "VARCHAR"),
            enforced("TÉXT", "VARCHAR"),
            enforced("INT", "INTEGER"),
            enforced("INT", "VARCHAR"),
            enforced("TÉXT", "VARCHAR"),
        ],
        expected_lines: &[
            "K002 error declared:0 column 'amount' inferred as VARCHAR but declared type is INT [amount: inferred VARCHAR]",
            "K002 error declared:0 column 'amount' inferred as VARCHAR but declared type is T\u{c9}XT [amount: inferred VARCHAR]",
            "K002 error declared:0 column 'amount' inferred as VARCHAR but declared type is INT [amount: inferred VARCHAR]",
            "K002 error declared:0 column 'amount' inferred as VARCHAR but declared type is T\u{c9}XT [amount: inferred VARCHAR]",
        ],
    }];
    for test_case in test_cases {
        let request = |models: Vec<ContractModel>| ContractRequest {
            dialect: "duckdb".to_owned(),
            implicit_column_contracts: true,
            staged_promotion: true,
            models,
        };
        let together: Vec<String> = evaluate_model_contracts(&request(test_case.models.clone()))
            .expect("duckdb types normalize")
            .iter()
            .flat_map(|diagnostics| outcome_lines(diagnostics))
            .collect();
        let alone: Vec<String> = test_case
            .models
            .iter()
            .flat_map(|model| {
                evaluate_model_contracts(&request(vec![model.clone()]))
                    .expect("duckdb types normalize")
            })
            .flat_map(|diagnostics| outcome_lines(&diagnostics))
            .collect();

        assert_eq!(together, alone, "{}", test_case.description);
        assert_eq!(
            together, test_case.expected_lines,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_declared_name_differing_only_in_case_when_evaluating_then_the_dialect_decides_the_match()
{
    let test_cases = [
        CaseOnlyNameTestCase {
            description: "BigQuery compares column names without case",
            dialect: "bigquery",
            declared_name: "Order_ID",
            inferred_name: "order_id",
            expected_lines: &[],
        },
        CaseOnlyNameTestCase {
            description: "DuckDB compares column names without case",
            dialect: "duckdb",
            declared_name: "Order_ID",
            inferred_name: "order_id",
            expected_lines: &[],
        },
        CaseOnlyNameTestCase {
            description: "PostgreSQL folds both unquoted names to lower case",
            dialect: "postgres",
            declared_name: "Order_ID",
            inferred_name: "order_id",
            expected_lines: &[],
        },
        CaseOnlyNameTestCase {
            description: "Snowflake folds both unquoted names to upper case",
            dialect: "snowflake",
            declared_name: "Order_ID",
            inferred_name: "order_id",
            expected_lines: &[],
        },
        CaseOnlyNameTestCase {
            description: "a quoted declared name keeps its case",
            dialect: "postgres",
            declared_name: "\"Order_ID\"",
            inferred_name: "order_id",
            expected_lines: &[
                "K005 error output:order_id column 'order_id' is not declared in enforced contract \
                 for model 'orders'",
                "K001 error declared:0 enforced contract column '\"Order_ID\"' was not found in \
                 statically inferred output for model 'orders'",
            ],
        },
        CaseOnlyNameTestCase {
            description: "a mixed-case PostgreSQL output name comes from a quoted alias and keeps its case",
            dialect: "postgres",
            declared_name: "orderid",
            inferred_name: "OrderId",
            expected_lines: &[
                "K005 error output:OrderId column 'OrderId' is not declared in enforced contract \
                 for model 'orders'",
                "K001 error declared:0 enforced contract column 'orderid' was not found in \
                 statically inferred output for model 'orders'",
            ],
        },
        CaseOnlyNameTestCase {
            description: "DuckDB tells non-ASCII letters apart by case",
            dialect: "duckdb",
            declared_name: "\u{e4}",
            inferred_name: "\u{c4}",
            expected_lines: &[
                "K005 error output:\u{c4} column '\u{c4}' is not declared in enforced contract \
                 for model 'orders'",
                "K001 error declared:0 enforced contract column '\u{e4}' was not found in \
                 statically inferred output for model 'orders'",
            ],
        },
        CaseOnlyNameTestCase {
            description: "ClickHouse names keep their case",
            dialect: "clickhouse",
            declared_name: "Order_ID",
            inferred_name: "order_id",
            expected_lines: &[
                "K005 error output:order_id column 'order_id' is not declared in enforced contract \
                 for model 'orders'",
                "K001 error declared:0 enforced contract column 'Order_ID' was not found in \
                 statically inferred output for model 'orders'",
            ],
        },
    ];
    for test_case in test_cases {
        let request = ContractRequest {
            dialect: test_case.dialect.to_owned(),
            implicit_column_contracts: true,
            staged_promotion: true,
            models: vec![with_inferred(
                model(
                    Some("enforced"),
                    Some(schema(
                        vec![declared(test_case.declared_name, None, true)],
                        false,
                    )),
                ),
                vec![inferred(test_case.inferred_name, None, false)],
            )],
        };

        let outcomes: Vec<Vec<ContractDiagnostic>> =
            evaluate_model_contracts(&request).expect("types normalize");
        assert_eq!(
            outcomes
                .iter()
                .flat_map(|diagnostics| outcome_lines(diagnostics))
                .collect::<Vec<_>>(),
            test_case.expected_lines,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_dialect_no_native_module_reads_when_comparing_types_then_types_are_not_compared() {
    let test_cases = [
        UnknownDialectTestCase {
            description: "an enforced contract under a dialect no native module reads",
            dialect: "trino",
            expected_compared: false,
        },
        UnknownDialectTestCase {
            description: "an enforced contract under a dialect no adapter ships",
            dialect: "mysql",
            expected_compared: false,
        },
        UnknownDialectTestCase {
            description: "the same contract under DuckDB reports its mismatch",
            dialect: "duckdb",
            expected_compared: true,
        },
    ];
    for test_case in test_cases {
        let request = ContractRequest {
            dialect: test_case.dialect.to_owned(),
            implicit_column_contracts: true,
            staged_promotion: true,
            models: vec![with_inferred(
                model(
                    Some("enforced"),
                    Some(schema(
                        vec![declared("amount", Some("VARCHAR"), false)],
                        false,
                    )),
                ),
                vec![inferred("amount", Some("INTEGER"), false)],
            )],
        };

        let findings = evaluate_model_contracts(&request).map_err(|error| error.message());
        assert_eq!(
            findings.map(|models| models.iter().any(|model| !model.is_empty())),
            Ok(test_case.expected_compared),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_snowflake_integer_precisions_when_a_build_casts_to_declared_types_then_only_narrower_ones_fit()
 {
    let test_cases = [
        CastingBuildTestCase {
            description: "a narrower integer NUMBER fits a staged table's declared NUMBER",
            declared_type: "NUMBER(38,0)",
            inferred_type: "NUMBER(18,0)",
            materialized: "table",
            incremental_mode: None,
            staged_promotion: true,
            expected_mismatch: false,
        },
        CastingBuildTestCase {
            description: "a one-digit integer literal fits a declared INT",
            declared_type: "INT",
            inferred_type: "NUMBER(1,0)",
            materialized: "table",
            incremental_mode: None,
            staged_promotion: true,
            expected_mismatch: false,
        },
        CastingBuildTestCase {
            description: "a merge incremental casts its delta before storing it",
            declared_type: "NUMBER(38,0)",
            inferred_type: "NUMBER(18,0)",
            materialized: "incremental",
            incremental_mode: Some("merge"),
            staged_promotion: true,
            expected_mismatch: false,
        },
        CastingBuildTestCase {
            description: "an equal precision stays equal",
            declared_type: "NUMBER(18,0)",
            inferred_type: "NUMBER(18,0)",
            materialized: "view",
            incremental_mode: None,
            staged_promotion: true,
            expected_mismatch: false,
        },
        CastingBuildTestCase {
            description: "a wider inferred precision would not fit",
            declared_type: "NUMBER(18,0)",
            inferred_type: "NUMBER(38,0)",
            materialized: "table",
            incremental_mode: None,
            staged_promotion: true,
            expected_mismatch: true,
        },
        CastingBuildTestCase {
            description: "a declared scale of 2 is not an integer",
            declared_type: "NUMBER(38,2)",
            inferred_type: "NUMBER(38,0)",
            materialized: "table",
            incremental_mode: None,
            staged_promotion: true,
            expected_mismatch: true,
        },
        CastingBuildTestCase {
            description: "an inferred scale of 2 is not an integer",
            declared_type: "NUMBER(38,0)",
            inferred_type: "NUMBER(18,2)",
            materialized: "table",
            incremental_mode: None,
            staged_promotion: true,
            expected_mismatch: true,
        },
        CastingBuildTestCase {
            description: "an integer is not a string",
            declared_type: "VARCHAR",
            inferred_type: "INTEGER",
            materialized: "table",
            incremental_mode: None,
            staged_promotion: true,
            expected_mismatch: true,
        },
        CastingBuildTestCase {
            description: "a view stores the query's own type",
            declared_type: "NUMBER(38,0)",
            inferred_type: "NUMBER(18,0)",
            materialized: "view",
            incremental_mode: None,
            staged_promotion: true,
            expected_mismatch: true,
        },
        CastingBuildTestCase {
            description: "a snapshot does not cast its delta",
            declared_type: "NUMBER(38,0)",
            inferred_type: "NUMBER(18,0)",
            materialized: "snapshot",
            incremental_mode: None,
            staged_promotion: true,
            expected_mismatch: true,
        },
        CastingBuildTestCase {
            description: "a microbatch checks the schema before it casts",
            declared_type: "NUMBER(38,0)",
            inferred_type: "NUMBER(18,0)",
            materialized: "incremental",
            incremental_mode: Some("microbatch"),
            staged_promotion: true,
            expected_mismatch: true,
        },
        CastingBuildTestCase {
            description: "immediate promotion does not cast",
            declared_type: "NUMBER(38,0)",
            inferred_type: "NUMBER(18,0)",
            materialized: "table",
            incremental_mode: None,
            staged_promotion: false,
            expected_mismatch: true,
        },
    ];
    for test_case in test_cases {
        let mut model: ContractModel = with_inferred(
            model(
                None,
                Some(schema(
                    vec![declared("amount", Some(test_case.declared_type), false)],
                    true,
                )),
            ),
            vec![inferred("amount", Some(test_case.inferred_type), false)],
        );
        model.materialized = Some(test_case.materialized.to_owned());
        model.incremental_mode = test_case.incremental_mode.map(str::to_owned);
        let request = ContractRequest {
            dialect: "snowflake".to_owned(),
            implicit_column_contracts: true,
            staged_promotion: test_case.staged_promotion,
            models: vec![model],
        };

        let diagnostics: Vec<Vec<ContractDiagnostic>> =
            evaluate_model_contracts(&request).expect("snowflake types normalize");
        assert_eq!(
            diagnostics
                .iter()
                .flatten()
                .any(|diagnostic| diagnostic.code == "K002"),
            test_case.expected_mismatch,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_sql_server_text_types_when_checking_a_contract_then_any_two_are_one_type_of_any_length() {
    let test_cases = [
        SqlServerTextTestCase {
            description: "a VARCHAR with a length meets a bare VARCHAR",
            declared: "VARCHAR",
            inferred: "VARCHAR(8)",
            expected_mismatch: false,
        },
        SqlServerTextTestCase {
            description: "a shorter declared length leaves the run to check each value",
            declared: "VARCHAR(5)",
            inferred: "VARCHAR(8)",
            expected_mismatch: false,
        },
        SqlServerTextTestCase {
            description: "VARCHAR(MAX) holds any VARCHAR",
            declared: "VARCHAR(MAX)",
            inferred: "VARCHAR(8)",
            expected_mismatch: false,
        },
        SqlServerTextTestCase {
            description: "NVARCHAR meets VARCHAR, the run checks the characters",
            declared: "VARCHAR(5)",
            inferred: "NVARCHAR(MAX)",
            expected_mismatch: false,
        },
        SqlServerTextTestCase {
            description: "a fixed-length CHAR meets VARCHAR",
            declared: "CHAR(3)",
            inferred: "VARCHAR(8)",
            expected_mismatch: false,
        },
        SqlServerTextTestCase {
            description: "NCHAR meets NVARCHAR",
            declared: "NCHAR(5)",
            inferred: "NVARCHAR(20)",
            expected_mismatch: false,
        },
        SqlServerTextTestCase {
            description: "TEXT meets NVARCHAR",
            declared: "TEXT",
            inferred: "NVARCHAR(20)",
            expected_mismatch: false,
        },
        SqlServerTextTestCase {
            description: "NTEXT meets VARCHAR",
            declared: "NTEXT",
            inferred: "VARCHAR(8)",
            expected_mismatch: false,
        },
        SqlServerTextTestCase {
            description: "text is not an integer",
            declared: "VARCHAR",
            inferred: "INT",
            expected_mismatch: true,
        },
        SqlServerTextTestCase {
            description: "text is not a datetime",
            declared: "VARCHAR(30)",
            inferred: "DATETIME",
            expected_mismatch: true,
        },
        SqlServerTextTestCase {
            description: "text is not binary",
            declared: "VARCHAR(8)",
            inferred: "VARBINARY(8)",
            expected_mismatch: true,
        },
        SqlServerTextTestCase {
            description: "text is not a unique identifier",
            declared: "NVARCHAR(36)",
            inferred: "UNIQUEIDENTIFIER",
            expected_mismatch: true,
        },
    ];
    for test_case in test_cases {
        let request = ContractRequest {
            dialect: "tsql".to_owned(),
            implicit_column_contracts: true,
            staged_promotion: true,
            models: vec![with_inferred(
                model(
                    Some("enforced"),
                    Some(schema(
                        vec![declared("tier", Some(test_case.declared), false)],
                        false,
                    )),
                ),
                vec![inferred("tier", Some(test_case.inferred), false)],
            )],
        };

        let findings = evaluate_model_contracts(&request).map_err(|error| error.message());
        assert_eq!(
            findings.map(|models| {
                models
                    .iter()
                    .flatten()
                    .any(|diagnostic| diagnostic.code == "K002")
            }),
            Ok(test_case.expected_mismatch),
            "{}",
            test_case.description
        );
    }
}
