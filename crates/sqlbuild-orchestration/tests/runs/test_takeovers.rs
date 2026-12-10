//! A run holding a node that an ended run started learns of that run when the scheduler ended it, so it can stop its statements first.

use std::collections::BTreeSet;

use crate::runs::main::execution::heartbeat_run::heartbeat_run;
use crate::runs::main::execution::run_execution::run_execution;
use crate::runs::tests::claim_helpers::keys;
use crate::runs::tests::helpers::request;
use crate::runs::tests::monitor_helpers::start_run;
use crate::runs::tests::takeover_helpers::{
    abandoned_then_killed, end, expected, killed_after_cancel, lost_worker, rebuild, setup,
    started_orders, worker_cancelled,
};
use crate::runs::tests::test_types::{GrantedTakeoverTestCase, TakeoverTestCase};
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_a_run_that_started_a_node_when_a_later_run_claims_the_node_then_it_learns_of_the_run_only_if_the_scheduler_ended_it()
 {
    let test_cases = [
        TakeoverTestCase {
            description: "Sqlite: a lost worker's run is taken over",
            backend: Backend::Sqlite,
            ending: lost_worker,
            rebuilt: &[],
            expected_takeover: Some(("ETL", 2)),
        },
        TakeoverTestCase {
            description: "Sqlite: a cancelled run whose worker was killed is taken over",
            backend: Backend::Sqlite,
            ending: killed_after_cancel,
            rebuilt: &[],
            expected_takeover: Some(("ETL", 2)),
        },
        TakeoverTestCase {
            description: "Sqlite: a run killed after its worker gave up on a running node is taken over",
            backend: Backend::Sqlite,
            ending: abandoned_then_killed,
            rebuilt: &[],
            expected_takeover: Some(("ETL", 2)),
        },
        TakeoverTestCase {
            description: "Sqlite: a run whose worker reported its own cancellation is not",
            backend: Backend::Sqlite,
            ending: worker_cancelled,
            rebuilt: &[],
            expected_takeover: None,
        },
        TakeoverTestCase {
            description: "Sqlite: a lost run is not once another run built the node since",
            backend: Backend::Sqlite,
            ending: lost_worker,
            rebuilt: &["orders"],
            expected_takeover: None,
        },
        TakeoverTestCase {
            description: "Postgres: a lost worker's run is taken over",
            backend: Backend::Postgres,
            ending: lost_worker,
            rebuilt: &[],
            expected_takeover: Some(("ETL", 2)),
        },
        TakeoverTestCase {
            description: "Postgres: a cancelled run whose worker was killed is taken over",
            backend: Backend::Postgres,
            ending: killed_after_cancel,
            rebuilt: &[],
            expected_takeover: Some(("ETL", 2)),
        },
        TakeoverTestCase {
            description: "Postgres: a run killed after its worker gave up on a running node is taken over",
            backend: Backend::Postgres,
            ending: abandoned_then_killed,
            rebuilt: &[],
            expected_takeover: Some(("ETL", 2)),
        },
        TakeoverTestCase {
            description: "Postgres: a run whose worker reported its own cancellation is not",
            backend: Backend::Postgres,
            ending: worker_cancelled,
            rebuilt: &[],
            expected_takeover: None,
        },
        TakeoverTestCase {
            description: "Postgres: a lost run is not once another run built the node since",
            backend: Backend::Postgres,
            ending: lost_worker,
            rebuilt: &["orders"],
            expected_takeover: None,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            let (lease, scope) = setup(store).await;
            let first = start_run(
                store,
                &lease,
                &request(scope, 1, 0, &["customers", "orders"]),
            )
            .await;
            started_orders(store, &first).await;
            end(store, (&lease, &first), test_case.ending).await;
            rebuild(store, (&lease, scope), test_case.rebuilt).await;
            let later = start_run(store, &lease, &request(scope, 3, 0, &["orders"])).await;
            let execution = run_execution(store, (later.request.run_id, later.claim_id))
                .await
                .expect("execution")
                .expect("claimed");
            assert_eq!(
                execution.takeovers,
                expected(&first, test_case.expected_takeover),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_run_waiting_on_a_node_when_its_holder_is_lost_then_the_heartbeat_granting_the_node_names_the_lost_run()
 {
    let test_cases = [
        GrantedTakeoverTestCase {
            description: "Sqlite: a lost worker's grant names its run",
            backend: Backend::Sqlite,
            ending: lost_worker,
            expected_while_held: &["orders"],
            expected_takeover: Some(("ETL", 2)),
        },
        GrantedTakeoverTestCase {
            description: "Sqlite: a killed cancelled run's grant names its run",
            backend: Backend::Sqlite,
            ending: killed_after_cancel,
            expected_while_held: &["orders"],
            expected_takeover: Some(("ETL", 2)),
        },
        GrantedTakeoverTestCase {
            description: "Postgres: a lost worker's grant names its run",
            backend: Backend::Postgres,
            ending: lost_worker,
            expected_while_held: &["orders"],
            expected_takeover: Some(("ETL", 2)),
        },
        GrantedTakeoverTestCase {
            description: "Postgres: a killed cancelled run's grant names its run",
            backend: Backend::Postgres,
            ending: killed_after_cancel,
            expected_while_held: &["orders"],
            expected_takeover: Some(("ETL", 2)),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            let (lease, scope) = setup(store).await;
            let holder = start_run(store, &lease, &request(scope, 1, 0, &["orders"])).await;
            started_orders(store, &holder).await;
            let waiter = start_run(store, &lease, &request(scope, 2, 0, &["orders"])).await;
            let waiting = heartbeat_run(store, (waiter.request.run_id, waiter.claim_id))
                .await
                .expect("heartbeat while held");
            assert_eq!(
                (waiting.waiting_nodes, waiting.takeovers),
                (keys(test_case.expected_while_held), Vec::new()),
                "{}: nothing to take over while the holder holds the node",
                test_case.description
            );
            end(store, (&lease, &holder), test_case.ending).await;
            let granted = heartbeat_run(store, (waiter.request.run_id, waiter.claim_id))
                .await
                .expect("heartbeat once granted");
            assert_eq!(
                (granted.waiting_nodes, granted.takeovers),
                (
                    BTreeSet::new(),
                    expected(&holder, test_case.expected_takeover)
                ),
                "{}: the grant names the run to stop",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
