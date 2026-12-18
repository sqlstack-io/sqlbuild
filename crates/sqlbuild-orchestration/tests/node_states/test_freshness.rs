//! A source's freshness is its newest observation's age when observed, judged against its age policy as `sqb freshness` judges it.

use serde_json::json;

use crate::node_states::_helpers::freshness::{observed_source, source_freshness};
use crate::node_states::models::FreshnessStatus;
use crate::node_states::tests::helpers::time;
use crate::node_states::tests::test_types::{ObservedSourceTestCase, SourceFreshnessTestCase};
use crate::warehouse_metadata::models::WarehouseFreshnessRecord;

const OBSERVED_AT: &str = "2026-11-24T12:00:00Z";

#[test]
fn given_a_source_observation_when_its_freshness_is_read_then_its_age_at_observation_is_judged_against_its_policy()
 {
    let policy = json!({"age_policy": {"warn_after": "1h", "error_after": "1d"}});
    let test_cases = [
        SourceFreshnessTestCase {
            description: "loaded half an hour before it was observed: pass",
            value_kind: "timestamp",
            data_version: "2026-11-24T11:30:00+00:00",
            freshness: policy.clone(),
            expected_status: Some(FreshnessStatus::Pass),
            expected_loaded_at: Some("2026-11-24T11:30:00Z"),
            expected_thresholds: (Some(3_600), Some(86_400)),
        },
        SourceFreshnessTestCase {
            description: "two hours old: past warn_after",
            value_kind: "timestamp",
            data_version: "2026-11-24T10:00:00+00:00",
            freshness: policy.clone(),
            expected_status: Some(FreshnessStatus::Warn),
            expected_loaded_at: Some("2026-11-24T10:00:00Z"),
            expected_thresholds: (Some(3_600), Some(86_400)),
        },
        SourceFreshnessTestCase {
            description: "two days old: past error_after",
            value_kind: "timestamp",
            data_version: "2026-11-22T12:00:00.250000+00:00",
            freshness: policy.clone(),
            expected_status: Some(FreshnessStatus::Error),
            expected_loaded_at: Some("2026-11-22T12:00:00.250Z"),
            expected_thresholds: (Some(3_600), Some(86_400)),
        },
        SourceFreshnessTestCase {
            description: "no age policy: loaded, but not judged",
            value_kind: "timestamp",
            data_version: "2026-11-20T00:00:00+00:00",
            freshness: json!({"strategy": "max_column"}),
            expected_status: None,
            expected_loaded_at: Some("2026-11-20T00:00:00Z"),
            expected_thresholds: (None, None),
        },
        SourceFreshnessTestCase {
            description: "a naive timestamp, which sqb freshness does not judge",
            value_kind: "timestamp",
            data_version: "2026-11-20T00:00:00",
            freshness: policy.clone(),
            expected_status: None,
            expected_loaded_at: Some("2026-11-20T00:00:00Z"),
            expected_thresholds: (Some(3_600), Some(86_400)),
        },
        SourceFreshnessTestCase {
            description: "an integer version has no load time",
            value_kind: "integer",
            data_version: "18446744073709551619",
            freshness: policy,
            expected_status: None,
            expected_loaded_at: None,
            expected_thresholds: (Some(3_600), Some(86_400)),
        },
    ];
    for test_case in test_cases {
        let record = WarehouseFreshnessRecord {
            event_id: None,
            state_database: None,
            state_schema: "main".into(),
            source_name: "raw__orders".into(),
            target_database: None,
            target_schema: Some("raw".into()),
            target_name: Some("orders".into()),
            run_id: "freshness-run".into(),
            strategy: "max_column".into(),
            value_kind: test_case.value_kind.into(),
            data_version: Some(test_case.data_version.into()),
            data_version_hash: "version".into(),
            observed_at: time(OBSERVED_AT),
        };
        let freshness = source_freshness(&record, &test_case.freshness);
        assert_eq!(
            (
                freshness.status,
                freshness.loaded_at,
                freshness.checked_at,
                (freshness.warn_after_seconds, freshness.error_after_seconds)
            ),
            (
                test_case.expected_status,
                test_case.expected_loaded_at.map(time),
                time(OBSERVED_AT),
                test_case.expected_thresholds
            ),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_source_definition_when_its_observations_are_matched_then_its_namespace_outranks_its_declared_schema()
 {
    let declared =
        json!({"name": "raw__orders", "database": null, "schema": "declared", "table": "orders"});
    let mut placed = declared.clone();
    placed["namespace"] = json!(["warehouse", "raw"]);
    let test_cases = [
        ObservedSourceTestCase {
            description: "a source the target places nowhere else is observed where it is declared",
            definition: declared,
            expected_database: None,
            expected_schema: Some("declared"),
        },
        ObservedSourceTestCase {
            description: "a source the target places in a namespace is observed there",
            definition: placed,
            expected_database: Some("warehouse"),
            expected_schema: Some("raw"),
        },
    ];
    for test_case in test_cases {
        let observed = observed_source(&test_case.definition).expect("a named source");
        assert_eq!(
            (
                observed.source_name.as_str(),
                observed.database.as_deref(),
                observed.schema.as_deref(),
                observed.table.as_deref()
            ),
            (
                "raw__orders",
                test_case.expected_database,
                test_case.expected_schema,
                Some("orders")
            ),
            "{}",
            test_case.description
        );
    }
}
