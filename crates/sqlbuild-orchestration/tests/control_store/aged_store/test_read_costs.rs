//! Each read the platform pages make does the same work on a store with months of location history as on a young one. Seeding hundreds of thousands of reports takes a while, so these run in the control store load gate, which sets `SQLBUILD_TEST_LOAD_GATE`.

use chrono::TimeDelta;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{Parameter, TransactionMode};

use crate::control_store::tests::aged_store::helpers::{
    POSTGRES_AGED_STORE, SQLITE_AGED_STORE, location_health_history, read_cost,
};
use crate::control_store::tests::aged_store::test_types::SinkReportCostTestCase;
use crate::control_store::tests::store_helpers::{close_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::_helpers::health::failing_sinks::{LOCATION_REPORTS_OF_KIND, sink_reports};
use crate::platform::constants::{LOCATION_SINK_KIND, SINK_REPORT_LIMIT, SINK_REPORT_WINDOW_DAYS};

/// Set by the control store load gate.
const GATE_VARIABLE: &str = "SQLBUILD_TEST_LOAD_GATE";

#[test]
fn given_20_sink_reports_this_week_among_20k_or_200k_other_location_reports_and_older_sink_reports_when_failing_sinks_are_read_then_the_read_stays_flat_through_an_index_condition()
 {
    let Ok(_) = std::env::var(GATE_VARIABLE) else {
        eprintln!("skipped: the control store load gate runs this with {GATE_VARIABLE} set");
        return;
    };
    let test_cases = [
        SinkReportCostTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            dialect: &SQLITE_AGED_STORE,
            recent: 20,
            history: ((2_000, 20_000), (20_000, 200_000)),
            expected_most_growth_percent: 150,
            expected_location_reports: 20,
        },
        SinkReportCostTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            dialect: &POSTGRES_AGED_STORE,
            recent: 20,
            history: ((2_000, 20_000), (20_000, 200_000)),
            expected_most_growth_percent: 150,
            expected_location_reports: 20,
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        let measure = |(older, others): (i64, i64)| {
            run(async {
                let fixture = location_health_history(
                    (test_case.backend, test_case.dialect),
                    (test_case.recent, older, others),
                )
                .await
                .expect("required backend");
                let store = &fixture.store;
                let transaction = begin(store, TransactionMode::Read).await.expect("read");
                let (transaction, reports) = sink_reports(transaction).await.expect("sink reports");
                commit(transaction).await.expect("commit");
                let located = reports
                    .iter()
                    .filter(|report| report.run_id.is_none())
                    .count();
                let cost = read_cost(
                    store,
                    test_case.dialect,
                    ("location sink reports", LOCATION_REPORTS_OF_KIND, |now| {
                        vec![
                            Parameter::Time(now - TimeDelta::days(SINK_REPORT_WINDOW_DAYS)),
                            Parameter::Text(LOCATION_SINK_KIND.to_owned()),
                            Parameter::Integer(SINK_REPORT_LIMIT),
                        ]
                    }),
                )
                .await;
                close_test_store(fixture).await;
                (located, cost)
            })
        };
        let (narrow_reports, narrow) = measure((test_case.history.0.0, test_case.history.1.0));
        let (wide_reports, wide) = measure((test_case.history.0.1, test_case.history.1.1));
        assert_eq!(
            (narrow_reports, wide_reports),
            (
                test_case.expected_location_reports,
                test_case.expected_location_reports
            ),
            "{}: the read finds every sink report of the week and none older",
            test_case.description
        );
        assert_eq!(
            wide.full_scans,
            Vec::<String>::new(),
            "{}: the read finds the week's sink reports through an index condition",
            test_case.description
        );
        assert!(
            wide.work <= narrow.work.max(1) * test_case.expected_most_growth_percent / 100,
            "{}: the read did {} units of work among {} other reports and {} among {}",
            test_case.description,
            wide.work,
            test_case.history.1.1,
            narrow.work,
            test_case.history.1.0
        );
        completed += 1;
    }
    assert_eq!(completed, 2, "every case runs on both backends");
}
