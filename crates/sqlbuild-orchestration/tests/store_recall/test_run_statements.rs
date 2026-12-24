//! A run's statement list read from a cursor lists only statements with new events, with bounded work.

use std::cell::Cell;
use std::collections::BTreeMap;

use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::store_recall::tests::helpers::{
    claimed_row, execute, finished_running_row, large_run_sql, publish_recall, read_statements,
    rows_read, scoped_statement_rows, settle_recall_events, statement_rows,
    until_a_read_waits_on_a_lock, whole_scans,
};
use crate::store_recall::tests::test_types::{
    LargeRunReadTestCase, SharedPageTestCase, StatementCursorTestCase,
};
use crate::warehouse_history::_helpers::run_recall::{
    NESTED_INVOCATIONS, page_sql, shared_run_statements, summaries_sql,
};
use dagnet_store::store::models::{ControlStore, Parameter};
use dagnet_store::store::testing::STATEMENTS;

#[test]
fn given_a_runs_statements_when_reading_on_from_a_cursor_then_only_statements_with_new_events_are_listed_in_full()
 {
    let test_cases = [
        StatementCursorTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_whole: 4,
            expected_unchanged: 0,
            expected_changed: &[("worker/orders/session#running", "completed")],
            expected_pages: 4,
        },
        StatementCursorTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_whole: 4,
            expected_unchanged: 0,
            expected_changed: &[("worker/orders/session#running", "completed")],
            expected_pages: 4,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            publish_recall(store, &scoped_statement_rows())
                .await
                .expect("publish statements");
            let whole = read_statements(store, (0, 100)).await;
            let cursor = whole[0].cursor;
            let unchanged = read_statements(store, (cursor, 100)).await;
            publish_recall(store, &[finished_running_row("worker/orders/session")])
                .await
                .expect("publish a completion");
            let changed: Vec<(String, Option<String>)> = read_statements(store, (cursor, 100))
                .await
                .into_iter()
                .map(|s| (s.statement_id, s.outcome))
                .collect();
            // One statement a page, each read starting at the last page's cursor, ends where a whole read does.
            let mut paged = BTreeMap::new();
            let mut after = 0;
            let mut pages = 0;
            for _ in 0..=test_case.expected_pages {
                let page = read_statements(store, (after, 1)).await;
                after = page.last().map_or(after, |s| s.cursor);
                pages += page.len();
                paged.extend(page.into_iter().map(|s| (s.statement_id, s.outcome)));
            }
            let fresh: BTreeMap<String, Option<String>> = read_statements(store, (0, 100))
                .await
                .into_iter()
                .map(|s| (s.statement_id, s.outcome))
                .collect();
            close_test_store(fixture).await;
            let expected_changed: Vec<(String, Option<String>)> = test_case
                .expected_changed
                .iter()
                .map(|(id, outcome)| ((*id).to_owned(), Some((*outcome).to_owned())))
                .collect();
            assert_eq!(
                (whole.len(), unchanged.len(), changed, pages, paged),
                (
                    test_case.expected_whole,
                    test_case.expected_unchanged,
                    expected_changed,
                    test_case.expected_pages,
                    fresh
                ),
                "{}",
                test_case.description
            );
        });
    }
}

#[test]
fn given_a_run_of_ten_thousand_statements_when_reading_its_statement_list_then_each_read_stays_within_its_budget()
 {
    let test_cases = [LargeRunReadTestCase {
        description: "PostgreSQL, a run of 10,000 statements beside another of 10,000",
        statements: 10_000,
        expected_pages: [5_000, 5_000, 0],
        max_store_statements: 4,
        max_rows_first_page: 36_000.0,
        max_rows_new_events: 100.0,
    }];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(Backend::Postgres).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            execute(store, &large_run_sql("orders", test_case.statements, 0)).await;
            execute(store, &large_run_sql("returns", test_case.statements, 0)).await;
            settle_recall_events(store).await;
            let counted = |page: (i64, u32)| {
                STATEMENTS.scope(Cell::new(0), async move {
                    let records = read_statements(store, page).await;
                    (records, STATEMENTS.with(Cell::get))
                })
            };
            let mut pages = Vec::new();
            let mut costs = Vec::new();
            let mut after = 0;
            let mut first_page = Vec::new();
            for _ in 0..3 {
                let (records, statements) = counted((after, 5_000)).await;
                after = records.last().map_or(after, |r| r.cursor);
                pages.push(records.len());
                costs.push(statements);
                first_page.extend(
                    records
                        .iter()
                        .take(5_000 - first_page.len().min(5_000))
                        .map(|r| r.statement_id.clone()),
                );
            }
            let invocations: Vec<String> = std::iter::once("worker/orders".to_owned())
                .chain((0..50).map(|part| format!("worker/orders/part-{part}")))
                .collect();
            let named = || {
                invocations
                    .iter()
                    .cloned()
                    .map(Parameter::Text)
                    .collect::<Vec<_>>()
            };
            let nested = || {
                vec![
                    Parameter::Text("worker/orders/".into()),
                    Parameter::Text("worker/orders0".into()),
                ]
            };
            let mut listed = named();
            listed.extend(first_page.iter().take(5_000).cloned().map(Parameter::Text));
            let mut paged = named();
            paged.extend([Parameter::Integer(0), Parameter::Integer(5_001)]);
            // The plans, not only their cost on this store: no read scans the events table whole,
            // whatever its statistics say.
            let mut scans =
                whole_scans(store, &page_sql(true, invocations.len()), paged.clone()).await;
            scans.extend(
                whole_scans(
                    store,
                    &summaries_sql(true, invocations.len(), 5_000),
                    listed.clone(),
                )
                .await,
            );
            let first_rows = rows_read(store, NESTED_INVOCATIONS, nested()).await
                + rows_read(store, &page_sql(true, invocations.len()), paged).await
                + rows_read(
                    store,
                    &summaries_sql(true, invocations.len(), 5_000),
                    listed,
                )
                .await;
            // Five statements arrive: the next read sees only them.
            execute(store, &large_run_sql("orders", 5, test_case.statements)).await;
            let (new, new_cost) = counted((after, 5_000)).await;
            let mut since = named();
            since.extend([Parameter::Integer(after), Parameter::Integer(5_001)]);
            let mut new_listed = named();
            new_listed.extend(new.iter().map(|r| Parameter::Text(r.statement_id.clone())));
            scans.extend(
                whole_scans(store, &page_sql(true, invocations.len()), since.clone()).await,
            );
            scans.extend(
                whole_scans(
                    store,
                    &summaries_sql(true, invocations.len(), new.len()),
                    new_listed.clone(),
                )
                .await,
            );
            let new_rows = rows_read(store, NESTED_INVOCATIONS, nested()).await
                + rows_read(store, &page_sql(true, invocations.len()), since).await
                + rows_read(
                    store,
                    &summaries_sql(true, invocations.len(), new.len()),
                    new_listed,
                )
                .await;
            costs.push(new_cost);
            close_test_store(fixture).await;
            assert_eq!(
                (
                    pages,
                    new.len(),
                    costs
                        .iter()
                        .all(|cost| *cost <= test_case.max_store_statements),
                    first_rows <= test_case.max_rows_first_page,
                    new_rows <= test_case.max_rows_new_events,
                    scans,
                ),
                (
                    test_case.expected_pages.to_vec(),
                    5,
                    true,
                    true,
                    true,
                    Vec::<String>::new()
                ),
                "{}: statements per read {costs:?}, rows read for the first page {first_rows}, for the new events {new_rows}; tables scanned whole are listed last",
                test_case.description
            );
        });
    }
}

#[test]
fn given_a_page_read_under_way_when_the_same_page_is_asked_for_after_a_commit_then_the_later_request_sees_it()
 {
    let test_cases = [SharedPageTestCase {
        description: "PostgreSQL, a read held on a lock after taking its snapshot",
        statement_id: "session#running",
        expected_held_outcome: "no_terminal",
        expected_later_outcome: "completed",
    }];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(Backend::Postgres).await else {
                return;
            };
            let store = fixture.store.clone();
            let ControlStore::Postgres(dagnet_store::store::models::PostgresStore { pool, .. }) =
                &store
            else {
                return;
            };
            migrate_store(&store).await.expect("migrate");
            let run_id = uuid::Uuid::now_v7();
            let worker = format!(
                "worker/{}",
                dagnet_server::runs::main::claims::claim_id::claim_id(run_id)
            );
            let session = format!("{worker}/session");
            publish_recall(&store, &statement_rows(std::slice::from_ref(&session)))
                .await
                .expect("publish statements");
            publish_recall(&store, &[claimed_row(run_id)])
                .await
                .expect("publish the claim");
            let ask = |store: ControlStore| {
                tokio::spawn(async move {
                    shared_run_statements(&store, run_id, (0, 100))
                        .await
                        .expect("statements")
                })
            };
            let mut lock = pool.begin().await.expect("begin lock");
            sqlx_core::query::query("LOCK TABLE recall_artifacts IN ACCESS EXCLUSIVE MODE")
                .execute(&mut *lock)
                .await
                .expect("hold artifacts");
            let held = ask(store.clone());
            until_a_read_waits_on_a_lock(pool).await;
            publish_recall(&store, &[finished_running_row(&session)])
                .await
                .expect("publish a completion");
            let later = ask(store.clone());
            tokio::task::yield_now().await;
            lock.commit().await.expect("release artifacts");
            let outcome = |records: &[crate::warehouse_history::models::RunStatementRecord]| {
                records
                    .iter()
                    .find(|r| r.statement_id == format!("{worker}/{}", test_case.statement_id))
                    .and_then(|r| r.outcome.clone())
            };
            let held = outcome(&held.await.expect("held read"));
            let later = outcome(&later.await.expect("later read"));
            drop(store);
            close_test_store(fixture).await;
            assert_eq!(
                (held.as_deref(), later.as_deref()),
                (
                    Some(test_case.expected_held_outcome),
                    Some(test_case.expected_later_outcome)
                ),
                "{}",
                test_case.description
            );
        });
    }
}
