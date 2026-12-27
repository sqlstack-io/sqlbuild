//! A run holding a node that an ended run started learns of that run when the scheduler ended it, so it can stop its statements first.

use crate::authorization::models::Action;
use crate::runs::models::SqlRunHost;
use std::collections::BTreeSet;

use chrono::{Duration, Utc};

use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::main::execution::run_execution::run_execution;
use crate::runs::tests::claim_helpers::keys;
use crate::runs::tests::helpers::{request, rows};
use crate::runs::tests::monitor_helpers::start_run;
use crate::runs::tests::takeover_helpers::{
    abandoned_then_killed, administrator, confirmation, end, ended_at, expected,
    failed_for_lost_run, killed_after_cancel, lost_while_stopping, lost_worker, rebuild,
    role_setup, setup, started_orders, viewer, warehouse_deadline, worker_cancelled,
};
use crate::runs::tests::test_types::{
    ClearsAtTestCase, ConfirmStoppedTestCase, GrantedTakeoverTestCase, RefusedConfirmationTestCase,
    TakeoverTestCase,
};
use dagnet_server::api::models::DefaultRole;
use dagnet_server::lost_runs::main::confirm_statements_stopped::confirm_statements_stopped;
use dagnet_server::lost_runs::main::read_person_target_lost_run_blocks::read_person_target_lost_run_blocks;
use dagnet_server::lost_runs::models::StaleClaimTimeout;
use dagnet_server::lost_runs::models::{
    ConfirmStoppedRequest, ConfirmedFrom, LostRunBlock, LostRunBlocks,
};
use dagnet_server::runs::constants::DEFAULT_STALE_CLAIM_TIMEOUT_SECONDS;
use dagnet_server::runs::main::lifecycle::read_person_lost_run_blocks::read_person_lost_run_blocks;
use dagnet_store::store::models::Parameter;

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
            expected_error_code: Some("R013"),
        },
        TakeoverTestCase {
            description: "Sqlite: a lost worker's run is taken over, its stopping Python step failed as external work",
            backend: Backend::Sqlite,
            ending: lost_while_stopping,
            rebuilt: &[],
            expected_takeover: Some(("ETL", 2)),
            expected_error_code: Some("R016"),
        },
        TakeoverTestCase {
            description: "Sqlite: a cancelled run whose worker was killed is taken over",
            backend: Backend::Sqlite,
            ending: killed_after_cancel,
            rebuilt: &[],
            expected_takeover: Some(("ETL", 2)),
            expected_error_code: None,
        },
        TakeoverTestCase {
            description: "Sqlite: a run killed after its worker gave up on a running node is taken over",
            backend: Backend::Sqlite,
            ending: abandoned_then_killed,
            rebuilt: &[],
            expected_takeover: Some(("ETL", 2)),
            expected_error_code: None,
        },
        TakeoverTestCase {
            description: "Sqlite: a run whose worker reported its own cancellation is not",
            backend: Backend::Sqlite,
            ending: worker_cancelled,
            rebuilt: &[],
            expected_takeover: None,
            expected_error_code: None,
        },
        TakeoverTestCase {
            description: "Sqlite: a lost run is not once another run built the node since",
            backend: Backend::Sqlite,
            ending: lost_worker,
            rebuilt: &["orders"],
            expected_takeover: None,
            expected_error_code: Some("R013"),
        },
        TakeoverTestCase {
            description: "Postgres: a lost worker's run is taken over",
            backend: Backend::Postgres,
            ending: lost_worker,
            rebuilt: &[],
            expected_takeover: Some(("ETL", 2)),
            expected_error_code: Some("R013"),
        },
        TakeoverTestCase {
            description: "Postgres: a lost worker's run is taken over, its stopping Python step failed as external work",
            backend: Backend::Postgres,
            ending: lost_while_stopping,
            rebuilt: &[],
            expected_takeover: Some(("ETL", 2)),
            expected_error_code: Some("R016"),
        },
        TakeoverTestCase {
            description: "Postgres: a cancelled run whose worker was killed is taken over",
            backend: Backend::Postgres,
            ending: killed_after_cancel,
            rebuilt: &[],
            expected_takeover: Some(("ETL", 2)),
            expected_error_code: None,
        },
        TakeoverTestCase {
            description: "Postgres: a run killed after its worker gave up on a running node is taken over",
            backend: Backend::Postgres,
            ending: abandoned_then_killed,
            rebuilt: &[],
            expected_takeover: Some(("ETL", 2)),
            expected_error_code: None,
        },
        TakeoverTestCase {
            description: "Postgres: a run whose worker reported its own cancellation is not",
            backend: Backend::Postgres,
            ending: worker_cancelled,
            rebuilt: &[],
            expected_takeover: None,
            expected_error_code: None,
        },
        TakeoverTestCase {
            description: "Postgres: a lost run is not once another run built the node since",
            backend: Backend::Postgres,
            ending: lost_worker,
            rebuilt: &["orders"],
            expected_takeover: None,
            expected_error_code: Some("R013"),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            let (lease, scope, roles) = role_setup(store).await;
            let first = start_run(
                store,
                &lease,
                &request(scope, 1, 0, &["customers", "orders"]),
            )
            .await;
            started_orders(store, &first).await;
            end(store, (&lease, &first), test_case.ending).await;
            let ended = rows(
                store,
                "SELECT error_code FROM sqb_run_nodes WHERE run_id=$1 AND kind='node' AND node_key='orders'",
                vec![Parameter::Id(first.request.run_id)],
            )
            .await;
            assert_eq!(
                ended[0]["error_code"].as_str(),
                test_case.expected_error_code,
                "{}: the code the ended run's orders failed with",
                test_case.description
            );
            rebuild(store, (&lease, scope), test_case.rebuilt).await;
            let claims_tab: Vec<(uuid::Uuid, BTreeSet<String>)> =
                read_person_target_lost_run_blocks::<Action, SqlRunHost>(
                    store,
                    (&roles.context, administrator(&roles)),
                    (scope.0, "development"),
                    (DefaultRole::None, StaleClaimTimeout::default()),
                )
                .await
                .expect("target read")
                .into_iter()
                .map(|block| (block.run_id, block.node_keys))
                .collect();
            assert_eq!(
                claims_tab,
                test_case
                    .expected_takeover
                    .map(|_| (first.request.run_id, BTreeSet::from(["orders".to_owned()])))
                    .into_iter()
                    .collect::<Vec<_>>(),
                "{}: the target's claims list the run exactly when a later run takes it over",
                test_case.description
            );
            let later = start_run(store, &lease, &request(scope, 3, 0, &["orders"])).await;
            let execution = run_execution(
                store,
                (later.request.run_id, later.claim_id),
                StaleClaimTimeout::default(),
            )
            .await
            .expect("execution")
            .expect("claimed");
            assert_eq!(
                execution.takeovers,
                expected(store, &first, test_case.expected_takeover).await,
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
            let waiting = dagnet_server::health::models::Liveness::from(store)
                .heartbeat::<crate::runs::models::SqlRunHost>(
                    (waiter.request.run_id, waiter.claim_id),
                    StaleClaimTimeout::default(),
                )
                .await
                .expect("heartbeat while held");
            assert_eq!(
                (waiting.waiting_nodes, waiting.takeovers),
                (keys(test_case.expected_while_held), Vec::new()),
                "{}: nothing to take over while the holder holds the node",
                test_case.description
            );
            end(store, (&lease, &holder), test_case.ending).await;
            let granted = dagnet_server::health::models::Liveness::from(store)
                .heartbeat::<crate::runs::models::SqlRunHost>(
                    (waiter.request.run_id, waiter.claim_id),
                    StaleClaimTimeout::default(),
                )
                .await
                .expect("heartbeat once granted");
            assert_eq!(
                (granted.waiting_nodes, granted.takeovers),
                (
                    BTreeSet::new(),
                    expected(store, &holder, test_case.expected_takeover).await
                ),
                "{}: the grant names the run to stop",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_lost_run_when_a_later_run_claims_its_node_then_the_block_clears_at_the_warehouse_deadline_or_after_the_stale_claim_timeout()
 {
    let test_cases = [
        ClearsAtTestCase {
            description: "Sqlite: no warehouse deadline: the default 30m after the run ended",
            backend: Backend::Sqlite,
            warehouse_deadline_in: None,
            stale_claim_timeout: "30m",
            expected_from_deadline: false,
            expected_seconds_after: 1_800,
        },
        ClearsAtTestCase {
            description: "Sqlite: no warehouse deadline: the configured 1h after the run ended",
            backend: Backend::Sqlite,
            warehouse_deadline_in: None,
            stale_claim_timeout: "1h",
            expected_from_deadline: false,
            expected_seconds_after: 3_600,
        },
        ClearsAtTestCase {
            description: "Sqlite: a warehouse deadline 2h out: 5m past it, even beyond the timeout",
            backend: Backend::Sqlite,
            warehouse_deadline_in: Some(7_200),
            stale_claim_timeout: "30m",
            expected_from_deadline: true,
            expected_seconds_after: 300,
        },
        ClearsAtTestCase {
            description: "Sqlite: a warehouse deadline long past: when the run ended",
            backend: Backend::Sqlite,
            warehouse_deadline_in: Some(-3_600),
            stale_claim_timeout: "30m",
            expected_from_deadline: false,
            expected_seconds_after: 0,
        },
        ClearsAtTestCase {
            description: "Postgres: no warehouse deadline: the default 30m after the run ended",
            backend: Backend::Postgres,
            warehouse_deadline_in: None,
            stale_claim_timeout: "30m",
            expected_from_deadline: false,
            expected_seconds_after: 1_800,
        },
        ClearsAtTestCase {
            description: "Postgres: no warehouse deadline: the configured 1h after the run ended",
            backend: Backend::Postgres,
            warehouse_deadline_in: None,
            stale_claim_timeout: "1h",
            expected_from_deadline: false,
            expected_seconds_after: 3_600,
        },
        ClearsAtTestCase {
            description: "Postgres: a warehouse deadline 2h out: 5m past it, even beyond the timeout",
            backend: Backend::Postgres,
            warehouse_deadline_in: Some(7_200),
            stale_claim_timeout: "30m",
            expected_from_deadline: true,
            expected_seconds_after: 300,
        },
        ClearsAtTestCase {
            description: "Postgres: a warehouse deadline long past: when the run ended",
            backend: Backend::Postgres,
            warehouse_deadline_in: Some(-3_600),
            stale_claim_timeout: "30m",
            expected_from_deadline: false,
            expected_seconds_after: 0,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            let (lease, scope, roles) = role_setup(store).await;
            let lost = start_run(store, &lease, &request(scope, 1, 0, &["orders"])).await;
            started_orders(store, &lost).await;
            let deadline = test_case
                .warehouse_deadline_in
                .map(|seconds| Utc::now() + Duration::seconds(seconds));
            warehouse_deadline(store, &lost, deadline).await;
            end(store, (&lease, &lost), lost_worker).await;
            let limit = StaleClaimTimeout::parse(test_case.stale_claim_timeout).expect("limit");
            let claims_tab: Vec<uuid::Uuid> =
                read_person_target_lost_run_blocks::<Action, SqlRunHost>(
                    store,
                    (&roles.context, administrator(&roles)),
                    (scope.0, "development"),
                    (DefaultRole::None, limit),
                )
                .await
                .expect("target read")
                .into_iter()
                .map(|block| block.run_id)
                .collect();
            let later = start_run(store, &lease, &request(scope, 3, 0, &["orders"])).await;
            let execution = run_execution(store, (later.request.run_id, later.claim_id), limit)
                .await
                .expect("execution")
                .expect("claimed");
            let ended = ended_at(store, lost.request.run_id).await;
            let anchor = deadline
                .filter(|_| test_case.expected_from_deadline)
                .unwrap_or(ended);
            assert_eq!(
                claims_tab,
                (anchor + Duration::seconds(test_case.expected_seconds_after) > Utc::now())
                    .then_some(lost.request.run_id)
                    .into_iter()
                    .collect::<Vec<_>>(),
                "{:?}: {}: the target's claims list the run until its block clears",
                test_case.backend,
                test_case.description
            );
            assert_eq!(
                execution
                    .takeovers
                    .iter()
                    .map(|takeover| takeover.clears_at.timestamp_micros())
                    .collect::<Vec<_>>(),
                vec![
                    (anchor + Duration::seconds(test_case.expected_seconds_after))
                        .timestamp_micros()
                ],
                "{:?}: {}",
                test_case.backend,
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_lost_run_when_a_confirmation_is_not_allowed_then_it_is_refused_with_the_reason() {
    let test_cases = [
        RefusedConfirmationTestCase {
            description: "Sqlite: a person who may only view is refused",
            backend: Backend::Sqlite,
            ending: lost_worker,
            rebuilt: &[],
            confirmer: viewer,
            reason: "The warehouse console shows no queries for ETL",
            expected_refusal: "control-plane operation denied: missing run.cancel permission for this target; granted by roles: operator, developer, admin",
        },
        RefusedConfirmationTestCase {
            description: "Sqlite: a confirmation without a reason is refused",
            backend: Backend::Sqlite,
            ending: lost_worker,
            rebuilt: &[],
            confirmer: administrator,
            reason: " ",
            expected_refusal: "invalid control-plane data: confirming a run's statements stopped needs a reason",
        },
        RefusedConfirmationTestCase {
            description: "Sqlite: a run whose worker reported its own end wasn't lost",
            backend: Backend::Sqlite,
            ending: worker_cancelled,
            rebuilt: &[],
            confirmer: administrator,
            reason: "The warehouse console shows no queries for ETL",
            expected_refusal: "wasn't lost",
        },
        RefusedConfirmationTestCase {
            description: "Sqlite: a lost run whose node another run has rebuilt blocks nothing",
            backend: Backend::Sqlite,
            ending: lost_worker,
            rebuilt: &["orders"],
            confirmer: administrator,
            reason: "The warehouse console shows no queries for ETL",
            expected_refusal: "no longer blocks any node",
        },
        RefusedConfirmationTestCase {
            description: "Postgres: a person who may only view is refused",
            backend: Backend::Postgres,
            ending: lost_worker,
            rebuilt: &[],
            confirmer: viewer,
            reason: "The warehouse console shows no queries for ETL",
            expected_refusal: "control-plane operation denied: missing run.cancel permission for this target; granted by roles: operator, developer, admin",
        },
        RefusedConfirmationTestCase {
            description: "Postgres: a confirmation without a reason is refused",
            backend: Backend::Postgres,
            ending: lost_worker,
            rebuilt: &[],
            confirmer: administrator,
            reason: " ",
            expected_refusal: "invalid control-plane data: confirming a run's statements stopped needs a reason",
        },
        RefusedConfirmationTestCase {
            description: "Postgres: a run whose worker reported its own end wasn't lost",
            backend: Backend::Postgres,
            ending: worker_cancelled,
            rebuilt: &[],
            confirmer: administrator,
            reason: "The warehouse console shows no queries for ETL",
            expected_refusal: "wasn't lost",
        },
        RefusedConfirmationTestCase {
            description: "Postgres: a lost run whose node another run has rebuilt blocks nothing",
            backend: Backend::Postgres,
            ending: lost_worker,
            rebuilt: &["orders"],
            confirmer: administrator,
            reason: "The warehouse console shows no queries for ETL",
            expected_refusal: "no longer blocks any node",
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            let (lease, scope, roles) = role_setup(store).await;
            let lost = start_run(store, &lease, &request(scope, 1, 0, &["orders"])).await;
            started_orders(store, &lost).await;
            end(store, (&lease, &lost), test_case.ending).await;
            rebuild(store, (&lease, scope), test_case.rebuilt).await;
            let refusal = confirm_statements_stopped::<SqlRunHost>(
                store,
                (&roles.context, Some((test_case.confirmer)(&roles))),
                (
                    lost.request.run_id,
                    &ConfirmStoppedRequest {
                        reason: test_case.reason.into(),
                        from: ConfirmedFrom::Cli,
                    },
                ),
            )
            .await
            .expect_err("refused")
            .to_string();
            assert!(
                refusal.contains(test_case.expected_refusal),
                "{:?}: {}: {refusal}",
                test_case.backend,
                test_case.description
            );
            assert_eq!(
                confirmation(store, lost.request.run_id).await,
                None,
                "{:?}: {}: nothing is recorded",
                test_case.backend,
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_lost_run_when_a_person_confirms_its_statements_stopped_then_later_runs_take_nothing_over_and_the_confirmation_is_recorded()
 {
    let test_cases = [
        ConfirmStoppedTestCase {
            description: "Sqlite: the administrator confirms a lost run",
            backend: Backend::Sqlite,
            expected_cleared: &["orders"],
        },
        ConfirmStoppedTestCase {
            description: "Postgres: the administrator confirms a lost run",
            backend: Backend::Postgres,
            expected_cleared: &["orders"],
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            let (lease, scope, roles) = role_setup(store).await;
            let lost = start_run(store, &lease, &request(scope, 1, 0, &["orders"])).await;
            started_orders(store, &lost).await;
            end(store, (&lease, &lost), lost_worker).await;
            let blocked = failed_for_lost_run(store, (&lease, scope)).await;
            let blocks = |run: uuid::Uuid| {
                read_person_lost_run_blocks::<Action, SqlRunHost>(
                    store,
                    (&roles.context, administrator(&roles)),
                    (scope.0, "development", run),
                    (DefaultRole::None, StaleClaimTimeout::default()),
                )
            };
            let target_blocks = || {
                read_person_target_lost_run_blocks::<Action, SqlRunHost>(
                    store,
                    (&roles.context, administrator(&roles)),
                    (scope.0, "development"),
                    (DefaultRole::None, StaleClaimTimeout::default()),
                )
            };
            let before = (
                blocks(lost.request.run_id)
                    .await
                    .expect("read")
                    .expect("run"),
                blocks(blocked.request.run_id)
                    .await
                    .expect("read")
                    .expect("run"),
                target_blocks().await.expect("target read"),
            );
            let api = crate::api::tests::helpers::start_api_with_authentication(
                store,
                dagnet_server::api::models::ApiAuthentication {
                    login: dagnet_server::api::models::HumanLogin::Password(
                        "https://control.example.com".into(),
                    ),
                    ..Default::default()
                },
            )
            .await;
            let client = dagnet_api::tls::main::client_builder::client_builder()
                .build()
                .expect("client");
            let target = format!(
                "{}/api/control/locations/{}/targets/development",
                api.url, scope.0
            );
            for (path, pointer) in [
                (format!("{target}/lost-run-blocks"), "/0"),
                (
                    format!("{target}/runs/{}/lost-run-blocks", blocked.request.run_id),
                    "/blocked_by/0",
                ),
            ] {
                let person = &roles.administrator;
                let answer = crate::api::tests::denials_helpers::person_send(
                    &client,
                    (&path, &person.bearer, &person.csrf),
                    None,
                )
                .await
                .error_for_status()
                .expect("lost blocks")
                .json::<serde_json::Value>()
                .await
                .expect("JSON");
                let block = answer.pointer(pointer).expect("lost block");
                assert_eq!(block["warehouse_user"], "ETL");
                assert!(block.get("writer").is_none());
            }
            crate::api::tests::helpers::stop_api(api).await;
            let confirm = ConfirmStoppedRequest {
                reason: "The warehouse console shows no queries for ETL".into(),
                from: ConfirmedFrom::Cli,
            };
            let confirmed = confirm_statements_stopped::<SqlRunHost>(
                store,
                (&roles.context, Some(administrator(&roles))),
                (lost.request.run_id, &confirm),
            )
            .await
            .expect("confirmed");
            let replayed = confirm_statements_stopped::<SqlRunHost>(
                store,
                (&roles.context, Some(administrator(&roles))),
                (lost.request.run_id, &confirm),
            )
            .await
            .expect("replay");
            let later = start_run(store, &lease, &request(scope, 3, 0, &["orders"])).await;
            let execution = run_execution(
                store,
                (later.request.run_id, later.claim_id),
                StaleClaimTimeout::default(),
            )
            .await
            .expect("execution")
            .expect("claimed");
            let cleared: BTreeSet<String> = test_case
                .expected_cleared
                .iter()
                .map(|node| (*node).to_owned())
                .collect();
            let lost_at = ended_at(store, lost.request.run_id).await;
            let block = LostRunBlock {
                run_id: lost.request.run_id,
                node_keys: cleared.clone(),
                lost_at,
                clears_at: lost_at + Duration::seconds(DEFAULT_STALE_CLAIM_TIMEOUT_SECONDS),
                writer: Some("ETL".into()),
            };
            let after = (
                blocks(lost.request.run_id)
                    .await
                    .expect("read")
                    .expect("run"),
                blocks(blocked.request.run_id)
                    .await
                    .expect("read")
                    .expect("run"),
                target_blocks().await.expect("target read"),
            );
            assert_eq!(
                (before, after),
                (
                    (
                        LostRunBlocks {
                            blocked_by: Vec::new(),
                            blocking: Some(block.clone())
                        },
                        LostRunBlocks {
                            blocked_by: vec![block.clone()],
                            blocking: None
                        },
                        vec![block],
                    ),
                    (
                        LostRunBlocks::default(),
                        LostRunBlocks::default(),
                        Vec::new()
                    ),
                ),
                "{:?}: {}: the lost run's page, the run it failed and the target's claims all offer the block until it is confirmed",
                test_case.backend,
                test_case.description
            );
            assert_eq!(
                (
                    (
                        confirmed.applied,
                        confirmed
                            .node_keys
                            .iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>()
                    ),
                    (
                        replayed.applied,
                        replayed
                            .node_keys
                            .iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>()
                    ),
                    execution.takeovers,
                ),
                (
                    (true, test_case.expected_cleared.to_vec()),
                    (false, test_case.expected_cleared.to_vec()),
                    Vec::new()
                ),
                "{:?}: {}: cleared once, and the later run takes nothing over",
                test_case.backend,
                test_case.description
            );
            assert_eq!(
                confirmation(store, lost.request.run_id).await,
                Some((
                    format!("principal:{}", administrator(&roles)),
                    ConfirmedFrom::Cli,
                    cleared,
                )),
                "{:?}: {}: the lost run records who confirmed it, from where, and what it cleared",
                test_case.backend,
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
