use crate::semantic_files::constants::{
    FILTER_HELP, MODEL_TABLE_HELP, NOT_TOML_HELP, TEMPLATE_HELP,
};
use crate::semantic_files::models::SemanticFailure;
use crate::semantic_files::models::{
    ExportEntry, FilterEntry, GrainEntry, MetricEntry, OneOrMany, SemanticFiles, StageFilterEntry,
    ViewEntry,
};
use crate::semantic_files::tests::helpers::{
    declaration_failure, declared, read_failure, read_files, strings,
};
use crate::semantic_files::tests::test_types::{SemanticFailureTestCase, SemanticFilesTestCase};

const FINANCE: &str = "[metric.revenue_per_order]\n\
    expr = \"revenue / order_count\"\n\
    label = \"Revenue per order\"\n\n\
    [metric.revenue_last_year]\n\
    metric = \"revenue\"\n\
    time_shift = \"1 year\"\n\
    filter = \"order__status = @enum(\\\"order_status\\\").COMPLETE\"\n\n\
    [metric.revenue_share]\n\
    metric = \"revenue\"\n\
    grain = { exclude = [\"customer__region\"] }\n\
    filter = { drop = [\"customer__region\"] }\n";
const SALES: &str = "[semantic_view.sales]\n\
    metrics = [\"revenue\", \"revenue_per_order\"]\n\
    dimensions = [\"customer__region\", \"order__ordered_at\"]\n\
    default_filters = [\"order__ordered_at >= @@ENV:REPORT_START\"]\n\
    rls = [\"customer__region = @@CTX:region\"]\n\
    export = { materialized = \"table\", schema = \"marts\" }\n";

#[test]
fn given_semantic_files_when_reading_then_returns_each_metric_and_view_with_its_file() {
    let test_cases = [
        SemanticFilesTestCase {
            description: "metrics and a view in nested files, a hidden draft skipped",
            files: &[
                ("semantic/finance.toml", FINANCE),
                ("semantic/views/sales.toml", SALES),
                ("semantic/.draft.toml", "not = [toml"),
            ],
            extra_paths: &[],
            expected_files: SemanticFiles {
                metrics: vec![
                    declared(
                        "semantic/finance.toml",
                        ("revenue_last_year", 5, 9),
                        MetricEntry {
                            metric: Some("revenue".to_owned()),
                            time_shift: Some("1 year".to_owned()),
                            filter: Some(FilterEntry::Rows(OneOrMany::One(
                                "order__status = @enum(\"order_status\").COMPLETE".to_owned(),
                            ))),
                            ..MetricEntry::default()
                        },
                    ),
                    declared(
                        "semantic/finance.toml",
                        ("revenue_per_order", 1, 9),
                        MetricEntry {
                            expr: Some("revenue / order_count".to_owned()),
                            label: Some("Revenue per order".to_owned()),
                            ..MetricEntry::default()
                        },
                    ),
                    declared(
                        "semantic/finance.toml",
                        ("revenue_share", 10, 9),
                        MetricEntry {
                            metric: Some("revenue".to_owned()),
                            grain: Some(GrainEntry {
                                keep_only: None,
                                exclude: Some(strings(&["customer__region"])),
                                include: None,
                                agg: None,
                            }),
                            filter: Some(FilterEntry::Stage(StageFilterEntry {
                                drop: Some(strings(&["customer__region"])),
                                replace: None,
                                extend: None,
                            })),
                            ..MetricEntry::default()
                        },
                    ),
                ],
                views: vec![declared(
                    "semantic/views/sales.toml",
                    ("sales", 1, 16),
                    ViewEntry {
                        metrics: strings(&["revenue", "revenue_per_order"]),
                        dimensions: strings(&["customer__region", "order__ordered_at"]),
                        default_filters: strings(&["order__ordered_at >= @@ENV:REPORT_START"]),
                        rls: strings(&["customer__region = @@CTX:region"]),
                        export: Some(ExportEntry {
                            materialized: "table".to_owned(),
                            schema: Some("marts".to_owned()),
                        }),
                        ..ViewEntry::default()
                    },
                )],
                texts: vec![
                    ("semantic/finance.toml".to_owned(), FINANCE.to_owned()),
                    ("semantic/views/sales.toml".to_owned(), SALES.to_owned()),
                ],
            },
        },
        SemanticFilesTestCase {
            description: "a project without a semantic folder",
            files: &[("sql/models/orders.sql", "SELECT 1")],
            extra_paths: &[],
            expected_files: SemanticFiles::default(),
        },
        SemanticFilesTestCase {
            description: "a semantic folder extra_paths gives to another tool",
            files: &[("semantic/models.yml", "semantic_models: []\n")],
            extra_paths: &["docs", "semantic/"],
            expected_files: SemanticFiles::default(),
        },
    ];
    for test_case in test_cases {
        let files: SemanticFiles = read_files(test_case.files, test_case.extra_paths);

        assert_eq!(files, test_case.expected_files, "{}", test_case.description);
    }
}

#[test]
fn given_invalid_semantic_files_when_reading_then_names_the_file_position_and_fix() {
    let test_cases = [
        SemanticFailureTestCase {
            description: "a model defined in TOML instead of its header",
            files: &[(
                "semantic/orders.toml",
                "[metric.revenue_share]\nmetric = \"revenue\"\n\n[semantic_model.orders]\nrelation = \"orders\"\n",
            )],
            expected_message: "semantic/orders.toml:4:2: [semantic_model.*] cannot be declared in a semantic file",
            expected_help: Some(MODEL_TABLE_HELP),
        },
        SemanticFailureTestCase {
            description: "a template in a metric filter",
            files: &[(
                "semantic/finance.toml",
                "[metric.revenue_last_year]\nmetric = \"revenue\"\nfilter = \"order__region = '{{ var('region') }}'\"\n",
            )],
            expected_message: "semantic/finance.toml:3:10: semantic files cannot use {{ }} or {% %} templates",
            expected_help: Some(TEMPLATE_HELP),
        },
        SemanticFailureTestCase {
            description: "a template in the second default filter of a view",
            files: &[(
                "semantic/sales.toml",
                "[semantic_view.sales]\nmetrics = [\"revenue\"]\ndefault_filters = [\"order__status = 'paid'\", \"order__ordered_at >= '{{ start }}'\"]\n",
            )],
            expected_message: "semantic/sales.toml:3:46: semantic files cannot use {{ }} or {% %} templates",
            expected_help: Some(TEMPLATE_HELP),
        },
        SemanticFailureTestCase {
            description: "a metric declared in two files",
            files: &[
                (
                    "semantic/a.toml",
                    "[metric.revenue_share]\nmetric = \"revenue\"\n",
                ),
                (
                    "semantic/b.toml",
                    "\n[metric.revenue_share]\nmetric = \"revenue\"\n",
                ),
            ],
            expected_message: "semantic/b.toml:2:9: metric 'revenue_share' is declared twice",
            expected_help: Some("semantic/a.toml declares it first; keep one definition"),
        },
        SemanticFailureTestCase {
            description: "a table semantic files do not hold",
            files: &[("semantic/a.toml", "[dimension.region]\nexpr = \"region\"\n")],
            expected_message: "semantic/a.toml:1:2: unknown semantic table 'dimension'",
            expected_help: Some("use one of: metric, semantic_view"),
        },
        SemanticFailureTestCase {
            description: "a misspelt metric key",
            files: &[(
                "semantic/a.toml",
                "[metric.revenue_share]\nmetric = \"revenue\"\ngrian = { exclude = [] }\n",
            )],
            expected_message: "semantic/a.toml:3:1: unknown field `grian`, expected one of `agg`, `expr`, `metric`, `filter`, `grain`, `time_shift`, `percentile`, `discrete`, `approximate`, `time_dimension`, `non_additive`, `label`, `description`, `hidden`",
            expected_help: None,
        },
        SemanticFailureTestCase {
            description: "a blank condition among a metric's row filters",
            files: &[(
                "semantic/a.toml",
                "[metric.paid_revenue]\nmetric = \"revenue\"\nfilter = [\"status = 'paid'\", \" \"]\n",
            )],
            expected_message: "semantic/a.toml:3:10: metric 'paid_revenue' has a blank or empty filter",
            expected_help: Some(FILTER_HELP),
        },
        SemanticFailureTestCase {
            description: "a stage filter on a metric that aggregates rows",
            files: &[(
                "semantic/a.toml",
                "[metric.order_total]\nagg = \"sum\"\nexpr = \"amount\"\nfilter = { drop = [\"order__status\"] }\n",
            )],
            expected_message: "semantic/a.toml:4:10: metric 'order_total' aggregates rows, so its filter is a row condition such as \"status = 'paid'\"; drop or replace query filters in a metric that sets metric = \"<this metric>\"",
            expected_help: Some(FILTER_HELP),
        },
        SemanticFailureTestCase {
            description: "a stage filter that drops and replaces",
            files: &[(
                "semantic/a.toml",
                "[metric.revenue_share]\nmetric = \"revenue\"\nfilter = { drop = [\"a\"], replace = [\"b = 1\"] }\n",
            )],
            expected_message: "semantic/a.toml:3:10: metric 'revenue_share' filter takes drop or replace, not both",
            expected_help: Some(FILTER_HELP),
        },
        SemanticFailureTestCase {
            description: "a file that is not TOML",
            files: &[("semantic/notes.md", "# notes\n")],
            expected_message: "semantic/notes.md:1:1: semantic/ holds only .toml files",
            expected_help: Some(NOT_TOML_HELP),
        },
        SemanticFailureTestCase {
            description: "a template in a metric's name",
            files: &[(
                "semantic/a.toml",
                "[metric.\"{{ prefix }}_revenue\"]\nmetric = \"revenue\"\n",
            )],
            expected_message: "semantic/a.toml:1:9: semantic files cannot use {{ }} or {% %} templates",
            expected_help: Some(TEMPLATE_HELP),
        },
        SemanticFailureTestCase {
            description: "a template statement in a view's dimensions",
            files: &[(
                "semantic/a.toml",
                "[semantic_view.sales]\ndimensions = [\"{% if x %}order__status{% endif %}\"]\n",
            )],
            expected_message: "semantic/a.toml:2:15: semantic files cannot use {{ }} or {% %} templates",
            expected_help: Some(TEMPLATE_HELP),
        },
        SemanticFailureTestCase {
            description: "a stage filter that changes nothing",
            files: &[(
                "semantic/a.toml",
                "[metric.revenue_share]\nmetric = \"revenue\"\nfilter = {}\n",
            )],
            expected_message: "semantic/a.toml:3:10: metric 'revenue_share' has a blank or empty filter",
            expected_help: Some(FILTER_HELP),
        },
        SemanticFailureTestCase {
            description: "a stage filter dropping a blank dimension",
            files: &[(
                "semantic/a.toml",
                "[metric.revenue_share]\nmetric = \"revenue\"\nfilter = { drop = [\"\"] }\n",
            )],
            expected_message: "semantic/a.toml:3:10: metric 'revenue_share' has a blank or empty filter",
            expected_help: Some(FILTER_HELP),
        },
    ];
    for test_case in test_cases {
        let failure: SemanticFailure = read_failure(test_case.files);

        assert_eq!(
            failure,
            declaration_failure(test_case.expected_message, test_case.expected_help),
            "{}",
            test_case.description
        );
    }
}
