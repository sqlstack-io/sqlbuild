use std::convert::Infallible;

use crate::rule_results::main::duplicate_literal_hints::duplicate_literal_hints;
use crate::rule_results::main::format_result::format_result;
use crate::rule_results::main::format_rule_run_line::format_rule_run_line;
use crate::rule_results::main::format_rules_progress::format_rules_progress;
use crate::rule_results::main::group_unevaluated::group_unevaluated;
use crate::rule_results::models::{ResultCounts, RuleFinding, RulesBreakdown};
use crate::rule_results::tests::helpers::unevaluated;
use crate::rule_results::tests::test_types::{
    GroupTestCase, HintTestCase, ProgressTestCase, ResultTestCase, RuleRunLineTestCase,
};

const SUFFIX: &str = " and reference it with `@const` in each file. R.";

#[test]
fn given_repeated_long_literals_when_hinting_then_matches_python_wording() {
    let test_cases = [
        HintTestCase {
            description: "two files in one folder share a local constants folder",
            paths: vec!["sql/models/a/x.sql", "sql/models/a/y.sql"],
            expected_hint: Some(
                "The identical literal also appears in sql/models/a/y.sql; their nearest common folder is `sql/models/a`, so declare it once in `sql/models/a/_sqlbuild/_constants/`",
            ),
        },
        HintTestCase {
            description: "a declaration group file and subfolders inherit constants",
            paths: vec![
                "sql/models/a/_sqlbuild/x.sql",
                "sql/models/a/b/y.sql",
                "sql/models/a/c/z.sql",
            ],
            expected_hint: Some(
                "The identical literal also appears in sql/models/a/b/y.sql, sql/models/a/c/z.sql; their nearest common folder is `sql/models/a`, so declare it once in `sql/models/a/_sqlbuild/constants/`",
            ),
        },
        HintTestCase {
            description: "paths sort by parts and only five are listed",
            paths: vec![
                "sql/models/a-b/x.sql",
                "sql/models/a/b/x.sql",
                "sql/models/a/y.sql",
                "m/1.sql",
                "m/2.sql",
                "m/3.sql",
                "m/4.sql",
            ],
            expected_hint: Some(
                "The identical literal also appears in m/1.sql, m/2.sql, m/3.sql, m/4.sql, sql/models/a/b/x.sql and 1 more; no folder below the project roots holds every use, so declare it once in top-level `sql/constants/`",
            ),
        },
        HintTestCase {
            description: "a literal in one file gets no hint",
            paths: vec!["sql/models/a/x.sql"],
            expected_hint: None,
        },
    ];

    for test_case in test_cases {
        let findings: Vec<RuleFinding> = test_case
            .paths
            .iter()
            .map(|path| RuleFinding {
                code: "SQLCLEAN044".to_owned(),
                path: (*path).to_owned(),
                line: 1,
                column: 8,
                remediation: "R.".to_owned(),
                ..RuleFinding::default()
            })
            .collect();
        let Ok(hinted) = duplicate_literal_hints(&findings, |_| {
            Ok::<Vec<String>, Infallible>(vec!["SELECT '\u{e9} long literal'".to_owned()])
        });

        assert_eq!(
            hinted[0],
            test_case
                .expected_hint
                .map(|hint| format!("{hint}{SUFFIX}")),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_rules_result_when_formatting_then_matches_python_text_and_json() {
    let test_cases = [
        ResultTestCase {
            description: "text lists affected rules, the fix note and unevaluated resources",
            json_output: false,
            expected_text: "sql/models/o.sql:3:4 [SQLCLEAN001] bad \u{e9}\n  Remediation: Fix it.\n  Affected Rules: A, B\n  Fix available: `sqb format --fix` applies it after compiler verification\nFound 1 Rules findings\n2 models evaluated, 1 resources could not be evaluated",
        },
        ResultTestCase {
            description: "JSON is indented, key-sorted and ASCII-escaped",
            json_output: true,
            expected_text: "{\n  \"cache_hits\": 1,\n  \"cache_misses\": 1,\n  \"evaluated_models\": 2,\n  \"finding_count\": 1,\n  \"findings\": [\n    {\n      \"affected_rules\": [\n        \"A\",\n        \"B\"\n      ],\n      \"code\": \"SQLCLEAN001\",\n      \"column\": 4,\n      \"fixable\": true,\n      \"line\": 3,\n      \"message\": \"bad \\u00e9\",\n      \"path\": \"sql/models/o.sql\",\n      \"remediation\": \"Fix it.\"\n    }\n  ],\n  \"unevaluated_resources\": 1\n}",
        },
    ];
    let finding = RuleFinding {
        code: "SQLCLEAN001".to_owned(),
        path: "sql/models/o.sql".to_owned(),
        line: 3,
        column: 4,
        message: "bad \u{e9}".to_owned(),
        remediation: "Fix it.".to_owned(),
        unevaluated: false,
        affected_rules: vec!["A".to_owned(), "B".to_owned()],
        fixable: true,
    };
    let counts = ResultCounts {
        evaluated_models: 2,
        unevaluated_resources: 1,
        cache_hits: 1,
        cache_misses: 1,
        elapsed_ms: None,
    };

    for test_case in test_cases {
        let rendered: String = format_result(
            std::slice::from_ref(&finding),
            counts,
            test_case.json_output,
        );

        assert_eq!(
            rendered, test_case.expected_text,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_rules_run_when_formatting_progress_then_counts_rules_and_findings_per_group() {
    let test_cases = [
        ProgressTestCase {
            description: "built-in rules alone give the totals and no group lines",
            built_in: (5_600, 205, 2),
            custom: (0, 0, 0),
            skipped_rules: None,
            verbose: None,
            expected_facts: "205 rules, 2 findings",
            expected_details: vec![],
        },
        ProgressTestCase {
            description: "project rules add a line per group, project rules first, with aligned counts and times",
            built_in: (5_600, 205, 0),
            custom: (13_400, 7, 1),
            skipped_rules: None,
            verbose: None,
            expected_facts: "212 rules, 1 finding",
            expected_details: vec![
                "project rules     7 rules  13.40s  (alongside built-in rules)",
                "built-in rules  205 rules   5.60s",
            ],
        },
        ProgressTestCase {
            description: "skipped type-proof rules follow as their own line",
            built_in: (100, 1, 0),
            custom: (0, 0, 0),
            skipped_rules: Some(vec!["SQBRCONTRACT105".into()]),
            verbose: None,
            expected_facts: "1 rule, 0 findings",
            expected_details: vec![
                "skipped type-proof rules (SQBRCONTRACT105) because SQL analysis is disabled",
            ],
        },
        ProgressTestCase {
            description: "an empty skipped list adds no line",
            built_in: (0, 3, 0),
            custom: (0, 0, 0),
            skipped_rules: Some(vec![]),
            verbose: None,
            expected_facts: "3 rules, 0 findings",
            expected_details: vec![],
        },
        ProgressTestCase {
            description: "--verbose lists the slowest project rules and each built-in stage",
            built_in: (3_080, 198, 0),
            custom: (7_940, 4, 0),
            skipped_rules: None,
            verbose: Some(RulesBreakdown {
                custom: vec![
                    ("XSQBR003".into(), "column_naming".into(), 920),
                    ("XSQBR012".into(), "folder_capacity".into(), 4_810),
                    ("XSQBR001".into(), "tiny".into(), 5),
                    ("XSQBR007".into(), "json_grain".into(), 2_100),
                ],
                stages: vec![
                    ("project-wide rules".into(), 100),
                    ("per-model rules".into(), 2_800),
                ],
            }),
            expected_facts: "202 rules, 0 findings",
            expected_details: vec![
                "project rules     4 rules  7.94s  (alongside built-in rules)",
                "  XSQBR012  folder_capacity  4.81s",
                "  XSQBR007  json_grain       2.10s",
                "  XSQBR003  column_naming    0.92s",
                "built-in rules  198 rules  3.08s",
                "  project-wide rules  0.10s",
                "  per-model rules     2.80s",
            ],
        },
        ProgressTestCase {
            description: "--verbose without project rules lists the built-in stages alone",
            built_in: (900, 5, 1),
            custom: (0, 0, 0),
            skipped_rules: None,
            verbose: Some(RulesBreakdown {
                custom: vec![],
                stages: vec![
                    ("per-model rules".into(), 800),
                    ("Python rules".into(), 10_100),
                ],
            }),
            expected_facts: "5 rules, 1 finding",
            expected_details: vec!["per-model rules   0.80s", "Python rules     10.10s"],
        },
    ];
    for test_case in test_cases {
        let (facts, details): (String, Vec<String>) = format_rules_progress(
            test_case.built_in,
            test_case.custom,
            test_case.skipped_rules.as_deref(),
            test_case.verbose.as_ref(),
        );
        assert_eq!(
            (
                facts.as_str(),
                details.iter().map(String::as_str).collect::<Vec<_>>()
            ),
            (test_case.expected_facts, test_case.expected_details),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_unevaluated_findings_when_grouping_then_one_finding_per_path_and_reason() {
    let test_cases = [GroupTestCase {
        description: "two rules failing for one reason group into one sorted finding",
        findings: vec![
            unevaluated("SQBRB", 3),
            RuleFinding {
                code: "SQBRZ".into(),
                path: "sql/models/a.sql".into(),
                line: 1,
                ..RuleFinding::default()
            },
            unevaluated("SQBRA", 2),
        ],
        expected_codes: vec!["SQBRZ", "rules-unevaluated"],
        expected_messages: vec![
            "",
            "2 selected Rules could not evaluate this resource: too deep",
        ],
    }];
    for test_case in test_cases {
        let grouped: Vec<RuleFinding> = group_unevaluated(test_case.findings);
        let codes: Vec<&str> = grouped
            .iter()
            .map(|finding| finding.code.as_str())
            .collect();
        let messages: Vec<&str> = grouped
            .iter()
            .map(|finding| finding.message.as_str())
            .collect();
        assert_eq!(codes, test_case.expected_codes, "{}", test_case.description);
        assert_eq!(
            messages, test_case.expected_messages,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_rules_run_when_closing_then_names_what_ran_with_its_time_and_findings() {
    let one: Vec<(String, String)> = vec![("XSQBR012".into(), "folder_capacity".into())];
    let family: Vec<(String, String)> = vec![
        ("SQBR001".into(), "a".into()),
        ("SQBR002".into(), "b".into()),
    ];
    let test_cases = [
        RuleRunLineTestCase {
            description: "one rule names its code and slug",
            selector: "XSQBR012",
            rules: &one,
            elapsed_ms: 4_810,
            findings: 0,
            expected_line: "XSQBR012 folder_capacity  4.81s  0 findings",
        },
        RuleRunLineTestCase {
            description: "a family counts its rules, one finding singular",
            selector: "SQBR",
            rules: &family,
            elapsed_ms: 680,
            findings: 1,
            expected_line: "SQBR  2 rules  0.68s  1 finding",
        },
        RuleRunLineTestCase {
            description: "a few milliseconds round up to the hundredth",
            selector: "SQBR",
            rules: &family,
            elapsed_ms: 5,
            findings: 3,
            expected_line: "SQBR  2 rules  0.01s  3 findings",
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            format_rule_run_line(
                (test_case.selector, test_case.rules),
                test_case.elapsed_ms,
                test_case.findings
            ),
            test_case.expected_line,
            "{}",
            test_case.description
        );
    }
}
