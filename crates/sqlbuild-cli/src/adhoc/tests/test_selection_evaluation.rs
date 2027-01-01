//! A selection evaluates as `sqb build` resolves it, refusals point at their token, and the vocabulary counts nodes.

use dagnet_server::runs::models::SelectionField;
use dagnet_server::runs::models::{SelectionProblem, SelectionRefusal};
use sqlbuild_orchestration::runs::types::PastRuns;

use crate::adhoc::tests::helpers::{
    audited_orders_publication, orders_publication, owned_evaluation,
};
use crate::adhoc::tests::test_types::{
    RefusedPartTestCase, RefusedWordTestCase, SelectionEvaluationTestCase, VocabularyTestCase,
};

#[test]
fn given_typed_selections_when_evaluated_then_keys_or_located_refusals_match_sqb_build() {
    let test_cases = [
        SelectionEvaluationTestCase {
            description: "a tag selects its SQL resources and Python nodes",
            select: "tag:orders",
            exclude: "",
            expected_evaluation: Ok(&[
                "asset:partner_orders_file",
                "asset:request_carrier_collection",
                "model:orders",
                "model:stg_orders",
            ]),
        },
        SelectionEvaluationTestCase {
            description: "+ expands its own part before the kind narrows it",
            select: "kind:model,+orders",
            exclude: "",
            expected_evaluation: Ok(&["model:orders", "model:stg_orders"]),
        },
        SelectionEvaluationTestCase {
            description: "an unknown tag points at its token and suggests the closest tag",
            select: "customers tag:ordrs",
            exclude: "",
            expected_evaluation: Err((
                Some("S000"),
                "no SQL resources or Python nodes found with tag 'ordrs'",
                Some((SelectionField::Select, "tag:ordrs", 10, 19)),
                &["tag:orders"],
            )),
        },
        SelectionEvaluationTestCase {
            description: "an exclude typo is located there; the fix keeps its + and other parts",
            select: "tag:orders",
            exclude: "+kind:modle,tag:orders",
            expected_evaluation: Err((
                Some("S007"),
                "unknown node kind 'modle'",
                Some((SelectionField::Exclude, "+kind:modle,tag:orders", 0, 22)),
                &["+kind:model,tag:orders"],
            )),
        },
        SelectionEvaluationTestCase {
            description: "a bare name typo is fixed in its bare form",
            select: "custmers",
            exclude: "",
            expected_evaluation: Err((
                Some("S007"),
                "unknown selector name 'custmers'",
                Some((SelectionField::Select, "custmers", 0, 8)),
                &["customers"],
            )),
        },
        SelectionEvaluationTestCase {
            description: "an attached audit's typo suggests the audit by its name, without its target",
            select: "audit:not_null_order_id",
            exclude: "",
            expected_evaluation: Err((
                Some("S007"),
                "unknown audit name 'not_null_order_id'",
                Some((SelectionField::Select, "audit:not_null_order_id", 0, 23)),
                &["audit:not_null_orders_id"],
            )),
        },
        SelectionEvaluationTestCase {
            description: "a selection with nothing left is refused as a whole, not at a token",
            select: "customers",
            exclude: "customers",
            expected_evaluation: Err((
                None,
                "the selectors match no nodes in the current publication",
                None,
                &[],
            )),
        },
        SelectionEvaluationTestCase {
            description: "positions count UTF-16 code units, as JavaScript indexes the text",
            select: "tag:orders\u{3000}tag:nope",
            exclude: "",
            expected_evaluation: Err((
                Some("S000"),
                "no SQL resources or Python nodes found with tag 'nope'",
                Some((SelectionField::Select, "tag:nope", 11, 19)),
                &[],
            )),
        },
    ];
    let publication = audited_orders_publication();
    for test_case in test_cases {
        let actual = publication
            .evaluate((test_case.select, test_case.exclude), &PastRuns::new())
            .map_err(|problem| {
                Box::new(SelectionProblem {
                    help: None,
                    refused: None,
                    ..*problem
                })
            });
        assert_eq!(
            actual,
            owned_evaluation(test_case.expected_evaluation),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_publication_when_its_vocabulary_is_read_then_each_value_counts_the_nodes_it_selects() {
    let test_cases = [
        VocabularyTestCase {
            description: "a tag counts its SQL resources and Python nodes",
            entries_of: |vocabulary| &vocabulary.tags,
            expected_entries: &[("orders", 4)],
        },
        VocabularyTestCase {
            description: "a folder a path selector accepts counts the nodes below it at any depth",
            entries_of: |vocabulary| &vocabulary.paths,
            expected_entries: &[
                ("python/nodes", 4),
                ("python/nodes/fulfillment", 1),
                ("python/nodes/fulfillment/carrier_sync", 1),
                ("python/nodes/loaders", 2),
                ("python/nodes/orders", 1),
                ("python/nodes/orders/partner_export", 1),
                ("sql/models", 4),
                ("sql/models/marts", 3),
                ("sql/models/staging", 1),
            ],
        },
        VocabularyTestCase {
            description: "a job counts the nodes it selects",
            entries_of: |vocabulary| &vocabulary.jobs,
            expected_entries: &[("carrier_sync", 1)],
        },
        VocabularyTestCase {
            description: "a job group counts the nodes its jobs select",
            entries_of: |vocabulary| &vocabulary.job_groups,
            expected_entries: &[("carriers", 1)],
        },
        VocabularyTestCase {
            description: "sources and seeds are listed by name",
            entries_of: |vocabulary| &vocabulary.sources,
            expected_entries: &[("raw_shipments", 1)],
        },
        VocabularyTestCase {
            description: "a kind counts its nodes",
            entries_of: |vocabulary| &vocabulary.kinds,
            expected_entries: &[("asset", 2), ("loader", 2), ("model", 4), ("source", 1)],
        },
    ];
    let vocabulary = orders_publication().vocabulary();
    for test_case in test_cases {
        let actual: Vec<(&str, u64)> = (test_case.entries_of)(&vocabulary)
            .iter()
            .map(|entry| (entry.value.as_str(), entry.count))
            .collect();
        assert_eq!(
            actual, test_case.expected_entries,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_audits_when_the_vocabulary_is_read_then_each_audit_name_counts_its_targets() {
    let test_cases = [VocabularyTestCase {
        description: "each audit is listed once by name, counting every node it is attached to",
        entries_of: |vocabulary| &vocabulary.audits,
        expected_entries: &[
            ("not_null", 2),
            ("not_null_orders_id", 1),
            ("orders_match_payments", 1),
        ],
    }];
    let vocabulary = audited_orders_publication().vocabulary();
    for test_case in test_cases {
        let actual: Vec<(&str, u64)> = (test_case.entries_of)(&vocabulary)
            .iter()
            .map(|entry| (entry.value.as_str(), entry.count))
            .collect();
        assert_eq!(
            actual, test_case.expected_entries,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_refused_selectors_when_evaluated_then_the_refused_part_its_type_and_value_are_reported() {
    let test_cases = [
        RefusedPartTestCase {
            description: "a missing tag",
            select: "tag:finanse",
            expected_code: Some("S000"),
            expected_refused: Some(("tag:finanse", 0, "tag", "finanse")),
        },
        RefusedPartTestCase {
            description: "a folder with no models",
            select: "path:sql/models/mart",
            expected_code: Some("S009"),
            expected_refused: Some(("path:sql/models/mart", 0, "path", "sql/models/mart")),
        },
        RefusedPartTestCase {
            description: "an unknown job",
            select: "job:carrier_sink",
            expected_code: Some("S007"),
            expected_refused: Some(("job:carrier_sink", 0, "job", "carrier_sink")),
        },
        RefusedPartTestCase {
            description: "an unknown source",
            select: "source:raw_shipment",
            expected_code: Some("S007"),
            expected_refused: Some(("source:raw_shipment", 0, "source", "raw_shipment")),
        },
        RefusedPartTestCase {
            description: "an unknown seed",
            select: "seed:currencies",
            expected_code: Some("S007"),
            expected_refused: Some(("seed:currencies", 0, "seed", "currencies")),
        },
        RefusedPartTestCase {
            description: "an unknown kind",
            select: "kind:modle",
            expected_code: Some("S007"),
            expected_refused: Some(("kind:modle", 0, "kind", "modle")),
        },
        RefusedPartTestCase {
            description: "an unknown unit test",
            select: "test:orders_unique",
            expected_code: Some("S007"),
            expected_refused: Some(("test:orders_unique", 0, "test", "orders_unique")),
        },
        RefusedPartTestCase {
            description: "an unknown bare name",
            select: "custmers",
            expected_code: Some("S007"),
            expected_refused: Some(("custmers", 0, "name", "custmers")),
        },
        RefusedPartTestCase {
            description: "a name pattern matching nothing",
            select: "missing_*",
            expected_code: Some("S007"),
            expected_refused: Some(("missing_*", 0, "glob", "missing_*")),
        },
        RefusedPartTestCase {
            description: "the second comma part, with its + marker kept in the part but not the value",
            select: "tag:orders,+tag:finanse",
            expected_code: Some("S000"),
            expected_refused: Some(("+tag:finanse", 1, "tag", "finanse")),
        },
        RefusedPartTestCase {
            description: "a selection refused as a whole names no part",
            select: "customers --exclude customers",
            expected_code: None,
            expected_refused: None,
        },
    ];
    let publication = orders_publication();
    for test_case in test_cases {
        let (select, exclude) = test_case
            .select
            .split_once(" --exclude ")
            .unwrap_or((test_case.select, ""));
        let problem = publication
            .evaluate((select, exclude), &PastRuns::new())
            .err();
        assert_eq!(
            (
                problem.as_ref().and_then(|problem| problem.code.clone()),
                problem.and_then(|problem| problem.refused),
            ),
            (
                test_case.expected_code.map(str::to_owned),
                test_case
                    .expected_refused
                    .map(|(part, index, selector_type, value)| SelectionRefusal {
                        part: part.to_owned(),
                        index,
                        selector_type: selector_type.to_owned(),
                        value: value.to_owned(),
                    }),
            ),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_refused_command_when_checked_then_the_word_it_comes_from_is_located() {
    let test_cases = [
        RefusedWordTestCase {
            description: "a refused comma part is located inside its word",
            command: &["build", "-s", "job:carrier_sync,zzz"],
            expected_location: Some((2, "job:carrier_sync,zzz", 17, 20)),
        },
        RefusedWordTestCase {
            description: "offsets count UTF-16 code units, as JavaScript indexes strings",
            command: &["build", "-s", "customers,tag:📦"],
            expected_location: Some((2, "customers,tag:📦", 10, 16)),
        },
        RefusedWordTestCase {
            description: "the refused selector, not the first one, among several words",
            command: &["build", "-s", "customers", "tag:ordrs"],
            expected_location: Some((3, "tag:ordrs", 0, 9)),
        },
        RefusedWordTestCase {
            description: "a flag ad-hoc runs refuse",
            command: &["build", "-s", "customers", "--target", "production"],
            expected_location: Some((3, "--target", 0, 8)),
        },
        RefusedWordTestCase {
            description: "an abbreviated flag with an attached value covers only the flag",
            command: &["build", "--targ=production"],
            expected_location: Some((1, "--targ=production", 0, 6)),
        },
        RefusedWordTestCase {
            description: "an unknown flag",
            command: &["build", "--everything"],
            expected_location: Some((1, "--everything", 0, 12)),
        },
        RefusedWordTestCase {
            description: "a flag missing its value is the last one typed",
            command: &["build", "--vars", "day=1", "--vars"],
            expected_location: Some((3, "--vars", 0, 6)),
        },
        RefusedWordTestCase {
            description: "a bad value of a repeated flag is its first occurrence",
            command: &["build", "--concurrency", "x", "--concurrency", "4"],
            expected_location: Some((1, "--concurrency", 0, 13)),
        },
        RefusedWordTestCase {
            description: "a bad attached value of a repeated flag is the occurrence that has it",
            command: &["build", "--concurrency=4", "--concurrency=x"],
            expected_location: Some((2, "--concurrency=x", 0, 13)),
        },
        RefusedWordTestCase {
            description: "a value given to a flag that takes none is the occurrence that has it",
            command: &["build", "--full-refresh", "--full-refresh=x"],
            expected_location: Some((2, "--full-refresh=x", 0, 14)),
        },
        RefusedWordTestCase {
            description: "a flag's value that repeats the refused selector is not the selector",
            command: &["build", "--warehouse", "staging", "-s", "staging"],
            expected_location: Some((4, "staging", 0, 7)),
        },
        RefusedWordTestCase {
            description: "a refusal of the whole selection names no word",
            command: &["seed", "--select", "orders"],
            expected_location: None,
        },
    ];
    let publication = orders_publication();
    for test_case in test_cases {
        let command: Vec<String> = test_case
            .command
            .iter()
            .map(|word| (*word).to_owned())
            .collect();
        let refusal: String = publication
            .plan(&command, &PastRuns::new())
            .expect_err(test_case.description);
        let located: Option<(u32, String, u32, u32)> = publication
            .refused_word(&command, &PastRuns::new(), &refusal)
            .map(|location| (location.word, location.token, location.start, location.end));
        assert_eq!(
            located,
            test_case
                .expected_location
                .map(|(word, token, start, end)| (word, token.to_owned(), start, end)),
            "{}: {refusal}",
            test_case.description
        );
    }
}
