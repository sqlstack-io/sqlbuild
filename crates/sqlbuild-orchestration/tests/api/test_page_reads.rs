//! Every page of the web UI, its reads replayed against a target aged to production size, answers each read, and what each visit cost is reported, worst page first: on a first visit and a refresh, from one tab and ten at once, idle and while a group run writes its progress. It runs only where `SQLBUILD_TEST_LOAD_GATE` names its size: `pull_request` for the slice pull requests run, `nightly` for the production size. `SQLBUILD_PAGE_READS_REPORT` names a file to append the report to.

use std::io::Write;
use std::sync::atomic::Ordering;
use std::time::Duration;

use futures_util::future::OptionFuture;

use crate::api::models::ServerFacts;
use crate::api::tests::helpers::{start_api_with_facts, stop_api};
use crate::api::tests::page_reads_helpers::{
    aged_target, counts_rows, on_server_runtime, page_reads, report, resolved, run_group, visit,
};
use crate::api::tests::test_types::PageReadsTestCase;
use crate::api::tests::warehouse_history_helpers::{ORIGIN, login};
use crate::control_store::constants::SQLBUILD_STORE_HOST;
use crate::control_store::tests::aged_store::helpers::{POSTGRES_AGED_STORE, SQLITE_AGED_STORE};
use crate::control_store::tests::aged_store::test_types::AgedTargetHistory;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store_with};
use crate::control_store::tests::store_test_types::Backend;
use crate::health::models::ServerRequestThreshold;
use dagnet_server::api::models::{ApiAuthentication, HumanLogin};
use dagnet_store::store::models::StoreHost;

/// Selects which size runs; unset, none does.
const GATE_VARIABLE: &str = "SQLBUILD_TEST_LOAD_GATE";

/// A tenth of the production store, for pull requests.
const PULL_REQUEST_HISTORY: AgedTargetHistory = AgedTargetHistory {
    runs: 170,
    audit_results: 20_000,
    statistics: 140_000,
    fingerprints: 8_000,
    checks: 1_200,
    models: 2_000,
};

/// The production store's history for one target.
const NIGHTLY_HISTORY: AgedTargetHistory = AgedTargetHistory {
    runs: 1_700,
    audit_results: 200_000,
    statistics: 1_400_000,
    fingerprints: 80_000,
    checks: 1_200,
    models: 2_000,
};

#[test]
fn given_a_target_aged_to_production_size_when_each_page_is_visited_then_every_read_answers_and_its_cost_is_reported()
 {
    let test_cases = [
        PageReadsTestCase {
            description: "PostgreSQL, 100,000 Recall events",
            gate: "pull_request",
            backend: Backend::Postgres,
            dialect: &POSTGRES_AGED_STORE,
            events: 100_000,
            history: PULL_REQUEST_HISTORY,
            expected_failed: &[],
            expected_unresolved: &[],
        },
        PageReadsTestCase {
            description: "SQLite, 100,000 Recall events",
            gate: "pull_request",
            backend: Backend::Sqlite,
            dialect: &SQLITE_AGED_STORE,
            events: 100_000,
            history: PULL_REQUEST_HISTORY,
            expected_failed: &[],
            expected_unresolved: &[],
        },
        PageReadsTestCase {
            description: "PostgreSQL, 5,000,000 Recall events",
            gate: "nightly",
            backend: Backend::Postgres,
            dialect: &POSTGRES_AGED_STORE,
            events: 5_000_000,
            history: NIGHTLY_HISTORY,
            expected_failed: &[],
            expected_unresolved: &[],
        },
        PageReadsTestCase {
            description: "SQLite, 5,000,000 Recall events",
            gate: "nightly",
            backend: Backend::Sqlite,
            dialect: &SQLITE_AGED_STORE,
            events: 5_000_000,
            history: NIGHTLY_HISTORY,
            expected_failed: &[],
            expected_unresolved: &[],
        },
    ];
    let gate = std::env::var(GATE_VARIABLE).unwrap_or_default();
    for test_case in test_cases {
        let true = test_case.gate == gate else {
            continue;
        };
        on_server_runtime(async {
            // Seeding writes a whole history at a time, past what one writer turn may take.
            let host = StoreHost {
                stop_over_budget: |_| false,
                ..SQLBUILD_STORE_HOST
            };
            let Some(fixture_store) = open_test_store_with(test_case.backend, host).await else {
                return;
            };
            let store = &fixture_store.store;
            let target = aged_target(store, &test_case).await;
            // Recall keeps every request, not only slow ones, so each visit's statements and store time are known.
            let api = start_api_with_facts(
                store,
                ApiAuthentication {
                    login: HumanLogin::Password(ORIGIN.into()),
                    ..Default::default()
                },
                ServerFacts {
                    server_request_threshold: ServerRequestThreshold(Duration::ZERO),
                    ..ServerFacts::default()
                },
            )
            .await;
            let client = reqwest::Client::new();
            let cookie = login(&client, &api.url, "orders-admin").await;
            let (mut costs, mut unresolved) = (Vec::new(), Vec::new());
            let pages = page_reads();
            for during_run in [false, true] {
                let group = during_run.then(|| run_group(store, &target));
                for (page, visits) in &pages {
                    for (visit_name, reads) in visits {
                        // While a group runs, a first visit is what people wait on.
                        let true = (!during_run || visit_name == "first") else {
                            continue;
                        };
                        let Some(paths) = reads
                            .iter()
                            .map(|read| resolved(read, &target))
                            .collect::<Option<Vec<String>>>()
                        else {
                            unresolved.push(format!("{page} ({visit_name})"));
                            continue;
                        };
                        let first = visit_name == "first";
                        let scope = (store, api.url.as_str(), cookie.as_str());
                        // A first visit is also made from ten tabs at once; rows are counted for one idle tab.
                        for tabs in [1, 10].into_iter().filter(|&tabs| tabs == 1 || first) {
                            let count_rows =
                                tabs == 1 && first && !during_run && counts_rows(test_case.backend);
                            costs.push(
                                visit(
                                    scope,
                                    (page, visit_name, &paths),
                                    (tabs, during_run, count_rows),
                                )
                                .await,
                            );
                        }
                    }
                }
                // The writer finishes its write before the next phase, and before the store closes.
                OptionFuture::from(group.map(|(stop, writer)| {
                    stop.store(true, Ordering::Relaxed);
                    writer
                }))
                .await
                .transpose()
                .expect("the group run's writer");
            }
            let table = report(test_case.description, &costs);
            println!(
                "{table}\nNot replayed, naming what the aged target has none of: {unresolved:?}"
            );
            std::env::var_os("SQLBUILD_PAGE_READS_REPORT")
                .into_iter()
                .for_each(|path| {
                    let mut file = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(path)
                        .expect("report file");
                    writeln!(file, "{table}").expect("write the report");
                });
            let failed: Vec<String> = costs
                .iter()
                .flat_map(|cost| {
                    cost.failed
                        .iter()
                        .map(move |read| format!("{}: {read}", cost.page))
                })
                .collect();
            // Closed first, so a failing case leaves no aged database behind.
            stop_api(api).await;
            close_test_store(fixture_store).await;
            assert_eq!(
                (failed, unresolved),
                (
                    test_case
                        .expected_failed
                        .iter()
                        .map(|read| (*read).to_owned())
                        .collect(),
                    test_case
                        .expected_unresolved
                        .iter()
                        .map(|page| (*page).to_owned())
                        .collect()
                ),
                "{}: every page read answers on an aged store, and every page is replayed but those naming what it has none of",
                test_case.description
            );
        });
    }
}
