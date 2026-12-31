//! Contention and expiry exercise scheduler ownership against real databases, not fake clocks.

use crate::runs::models::SqlRunHost;
pub(crate) use crate::scheduler::main::_evaluate_trigger::evaluate_trigger;
use crate::scheduler::models::ProjectScheduler;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_control::scheduler::constants::RENEW_INTERVAL_SECONDS;
pub(crate) use dagnet_control::scheduler::main::acquire_lease::acquire_lease;
use dagnet_control::scheduler::main::check_lease::check_lease;
use dagnet_control::scheduler::main::renew_lease::renew_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::scheduler::models::SchedulerState;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;
use futures_util::{StreamExt, stream};
use uuid::Uuid;

use crate::control_store::tests::lease_helpers::expire_lease;
use crate::control_store::tests::replica_helpers::second_store;
use crate::control_store::tests::store_helpers::{close_store, close_test_store, open_test_store};
use crate::control_store::tests::store_test_types::Backend;

/// Renew `lease` every five seconds, as a running scheduler does, until a renewal fails.
pub(crate) fn hold_lease(
    store: &ControlStore,
    lease: &SchedulerLease,
) -> tokio::task::JoinHandle<()> {
    let store = store.clone();
    let renewals = stream::try_unfold(lease.clone(), move |lease| {
        let store = store.clone();
        async move {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            let started = std::time::Instant::now();
            renew_lease(&store, &lease)
                .await
                .map(|renewed| Some(((), renewed)))
                .inspect_err(|error| {
                    println!(
                        "lease holder stopped: renewal failed after {:?} with {error}; the lease was due to expire at {}",
                        started.elapsed(),
                        lease.expires_at
                    );
                })
        }
    });
    tokio::spawn(renewals.for_each(|_| async {}))
}

pub(crate) async fn leadership_contract(backend: Backend) -> Option<i64> {
    let test_store = open_test_store(backend).await?;
    let store = &test_store.store;
    migrate_store(store)
        .await
        .expect("migrate leadership store");
    let second = second_store(store).await;
    let (first, other) = tokio::join!(
        acquire_lease(store, (Uuid::now_v7(), None)),
        acquire_lease(&second, (Uuid::now_v7(), None))
    );
    let first = first.expect("first contender completes");
    let other = other.expect("second contender completes");
    assert_ne!(
        first.is_some(),
        other.is_some(),
        "exactly one concurrent contender is elected"
    );
    let lease = first.or(other).expect("one elected holder");
    let renewed = renew_lease(&second, &lease)
        .await
        .expect("live epoch renews");
    assert_eq!(renewed.epoch, lease.epoch);
    assert!(renewed.expires_at >= lease.expires_at);
    assert!(
        acquire_lease(store, (lease.holder, None))
            .await
            .expect("duplicate acquisition completes")
            .is_none()
    );
    let mut forged = lease.clone();
    forged.holder = Uuid::now_v7();
    assert!(matches!(
        renew_lease(store, &forged).await,
        Err(ControlError::Fenced(_))
    ));
    expire_lease(store).await;
    assert!(
        matches!(
            renew_lease(store, &lease).await,
            Err(ControlError::Fenced(_))
        ),
        "even an uncontested expired holder must reacquire a new epoch"
    );
    let successor = acquire_lease(&second, (Uuid::now_v7(), None))
        .await
        .expect("acquire expired lease")
        .expect("successor elected");
    assert!(matches!(
        renew_lease(store, &lease).await,
        Err(ControlError::Fenced(_))
    ));
    renew_lease(store, &successor)
        .await
        .expect("successor owns the current fence");
    let epoch = successor.epoch;
    close_store(second).await;
    close_test_store(test_store).await;
    Some(epoch)
}

/// The operator a test's manual run requests come from.
pub(crate) fn operator() -> dagnet_auth::credentials::models::AuditContext {
    dagnet_auth::credentials::models::AuditContext {
        actor: "test-operator".into(),
        granting_role: "control-store-owner".into(),
        request_id: Uuid::now_v7(),
        ip_address: None,
    }
}

/// A manual request for one run of `job_key` on the development target.
pub(crate) fn manual_run(location_id: Uuid, job_key: &str) -> crate::runs::models::JobRunRequest {
    crate::runs::models::JobRunRequest {
        run_id: Uuid::now_v7(),
        location_id,
        target: "development".into(),
        job_key: job_key.into(),
        reason: "Build it now".into(),
        priority: 0,
        window: None,
        full_refresh: false,
        select: Vec::new(),
        exclude: Vec::new(),
    }
}

/// Write every published job's definition back with the concurrency source an older release recorded.
pub(crate) async fn store_old_job_definitions(store: &ControlStore, source: &str) {
    use crate::runs::tests::helpers::{json_column, rows};
    use dagnet_store::store::main::begin::begin;
    use dagnet_store::store::main::commit::commit;
    use dagnet_store::store::main::query::query;
    use dagnet_store::store::models::{Parameter, TransactionMode};

    let jobs = rows(
        store,
        "SELECT job_key, definition_json FROM sqb_jobs",
        vec![],
    )
    .await;
    let mut transaction = begin(store, TransactionMode::Write).await.expect("begin");
    for job in jobs {
        let mut definition: serde_json::Value = json_column(&job["definition_json"]);
        definition["resolved_concurrency"]["source"] = serde_json::json!(source);
        (transaction, _) = query(
            transaction,
            "UPDATE sqb_jobs SET definition_json=$1 WHERE job_key=$2",
            vec![
                Parameter::Json(definition),
                Parameter::Text(job["job_key"].as_str().expect("job key").to_owned()),
            ],
        )
        .await
        .expect("store the old definition");
    }
    commit(transaction).await.expect("commit");
}

/// Point each snapshot's `jobs` and `groups` documents at old-form bodies under hashes of their own, as an older release stored them.
pub(crate) async fn store_old_documents(store: &ControlStore, source: &str) {
    use crate::runs::tests::helpers::rows;
    use dagnet_store::store::main::begin::begin;
    use dagnet_store::store::main::commit::commit;
    use dagnet_store::store::main::compress::compress;
    use dagnet_store::store::main::decompress::decompress;
    use dagnet_store::store::main::query::query;
    use dagnet_store::store::models::{Parameter, TransactionMode};

    let documents = rows(
        store,
        &format!(
            "SELECT b.document_hash, {} AS body FROM sqb_snapshot_documents d \
             JOIN sqb_documents b ON b.document_hash=d.document_hash WHERE d.kind IN ('jobs', 'groups')",
            match store {
                dagnet_store::store::models::ControlStore::Postgres(_) => "encode(b.body, 'hex')",
                dagnet_store::store::models::ControlStore::Sqlite(_) => "hex(b.body)",
            }
        ),
        vec![],
    )
    .await;
    let mut transaction = begin(store, TransactionMode::Write).await.expect("begin");
    for document in documents {
        let mut body: serde_json::Value =
            serde_json::from_slice(&decompress(&document["body"]).expect("body")).expect("JSON");
        for job in body.as_object_mut().expect("jobs or groups").values_mut() {
            job["resolved_concurrency"]["source"] = serde_json::json!(source);
        }
        let hash = document["document_hash"].as_str().expect("hash").to_owned();
        let old_hash = format!("{hash}-published-before-0004");
        (transaction, _) = query(
            transaction,
            "INSERT INTO sqb_documents (document_hash, body) VALUES ($1, $2)",
            vec![
                Parameter::Text(old_hash.clone()),
                Parameter::Bytes(
                    compress(&serde_json::to_vec(&body).expect("JSON")).expect("gzip"),
                ),
            ],
        )
        .await
        .expect("store the old document");
        (transaction, _) = query(
            transaction,
            "UPDATE sqb_snapshot_documents SET document_hash=$1 WHERE document_hash=$2",
            vec![Parameter::Text(old_hash), Parameter::Text(hash)],
        )
        .await
        .expect("point the snapshots at it");
    }
    commit(transaction).await.expect("commit");
}

/// A control-store result as a test compares it: `ok`, or the error as `Invalid("...")` and the like.
pub(crate) fn outcome<T>(result: Result<T, ControlError>) -> String {
    result.map_or_else(|error| format!("{error:?}"), |_| "ok".to_owned())
}

/// The scheduled orders snapshot with job `orders`, a group `nightly_group` of it and `triggers`, as a release before 0004 published it once its source is stored.
pub(crate) fn upgrade_snapshot(
    location_id: Uuid,
    triggers: serde_json::Value,
) -> crate::snapshots::models::SnapshotInput {
    let mut input = crate::scheduler::tests::contracts::ticks::helpers::snapshot(location_id);
    input.documents.insert(
        "jobs".into(),
        serde_json::json!({"orders": {"description": "Build orders", "selection": ["orders"],
            "resolved_concurrency": {"limit": 4}}}),
    );
    input.documents.insert(
        "groups".into(),
        serde_json::json!({"nightly_group": {"description": "Everything nightly",
            "selection": ["orders"], "jobs": {"orders": []}, "resolved_concurrency": {"limit": 4}}}),
    );
    input.documents.insert("triggers".into(), triggers);
    input
}

/// Report a claimed run as its worker does: started, each node with `node`, then finished with `run`; each report's outcome.
pub(crate) async fn report_run(
    store: &ControlStore,
    claim: &crate::runs::models::RunClaim,
    (node, run): (
        dagnet_server::runs::models::NodeOutcome,
        dagnet_server::runs::models::RunOutcome,
    ),
) -> Vec<String> {
    use crate::runs::models::RunChange;

    let mut changes = vec![RunChange::Started];
    changes.extend(
        claim
            .request
            .selection
            .iter()
            .map(|node_key| RunChange::NodeFinished {
                node_key: node_key.clone(),
                outcome: node,
                rows_affected: Some(1),
                table_rows: None,
                no_change_reason: None,
                error_code: None,
                skipped_because_of: None,
                error_message: None,
                phase: None,
                action: None,
                warnings: Vec::new(),
                soft_skip: false,
            }),
    );
    changes.push(RunChange::Finished {
        outcome: run,
        reason: "the worker finished".into(),
        reason_code: None,
        exit_code: Some(1),
        help: None,
    });
    report_changes(store, claim, changes).await
}

/// Report `changes` for a claimed run as its worker does; each report's outcome.
pub(crate) async fn report_changes(
    store: &ControlStore,
    claim: &crate::runs::models::RunClaim,
    changes: Vec<crate::runs::models::RunChange>,
) -> Vec<String> {
    use crate::runs::models::RunChangeRequest;
    use dagnet_server::runs::main::execution::change_run::change_run;
    use dagnet_server::runs::models::RunAuthority;

    let mut outcomes = Vec::new();
    for change in changes {
        let reported = change_run::<SqlRunHost>(
            store,
            RunAuthority::RunProcess {
                run_id: claim.request.run_id,
                claim_id: claim.claim_id,
            },
            &RunChangeRequest {
                event_id: Uuid::now_v7(),
                run_id: claim.request.run_id,
                claim_id: Some(claim.claim_id),
                change,
            },
        )
        .await;
        outcomes.push(outcome(reported));
    }
    outcomes
}

/// A control-store result as a test compares it: `ok`, or the error as people read it.
pub(crate) fn refusal<T>(result: Result<T, ControlError>) -> String {
    result.map_or_else(|error| error.to_string(), |_| "ok".to_owned())
}

/// Every run as `job status: reason`, by job then run.
pub(crate) async fn run_states(store: &ControlStore) -> Vec<String> {
    crate::runs::tests::helpers::rows(
        store,
        "SELECT job_key, status, status_reason FROM sqb_runs ORDER BY job_key, run_id",
        vec![],
    )
    .await
    .iter()
    .map(|row| {
        format!(
            "{} {}: {}",
            row["job_key"].as_str().unwrap_or_default(),
            row["status"].as_str().unwrap_or_default(),
            row["status_reason"].as_str().unwrap_or_default()
        )
    })
    .collect()
}

/// The live problems `principal_id` can see.
pub(crate) async fn problems(
    store: &ControlStore,
    principal_id: uuid::Uuid,
) -> crate::platform::models::PlatformProblems {
    crate::platform::tests::helpers::read_person_problems(
        store,
        principal_id,
        (
            dagnet_server::api::models::DefaultRole::None,
            crate::runs::models::RunLogRetention::default(),
        ),
    )
    .await
    .expect("problems")
}

/// The triggers the live problems list for `principal_id`: skipped ones as `name: reason`, then sensors checked again from scratch by name.
pub(crate) async fn trigger_problems(
    store: &ControlStore,
    principal_id: uuid::Uuid,
) -> (Vec<String>, Vec<String>) {
    let problems = problems(store, principal_id).await;
    (
        problems
            .skipped_triggers
            .into_iter()
            .map(|trigger| format!("{}: {}", trigger.name, trigger.reason))
            .collect(),
        problems
            .rechecked_sensors
            .into_iter()
            .map(|sensor| sensor.name)
            .collect(),
    )
}

/// The triggers the live problems list as skipped for `principal_id`, as `name: reason`.
pub(crate) async fn skipped_triggers(
    store: &ControlStore,
    principal_id: uuid::Uuid,
) -> Vec<String> {
    trigger_problems(store, principal_id).await.0
}

/// The calendars whose dropped times the live problems list for `principal_id`, as `name: time, time`.
pub(crate) async fn dropped_calendar_times(
    store: &ControlStore,
    principal_id: uuid::Uuid,
) -> Vec<String> {
    problems(store, principal_id)
        .await
        .dropped_calendar_times
        .into_iter()
        .map(|calendar| {
            let times: Vec<String> = calendar
                .times
                .iter()
                .map(|time| time.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
                .collect();
            format!("{}: {}", calendar.name, times.join(", "))
        })
        .collect()
}

/// Publish sensor `health_orders`, and a healthy `watch_overdue` that only notes events, in `location_id`, let them check once, apply `earlier_form`, then make them due again with a new overdue tick to see; the scheduler's state and `health_orders`.
pub(crate) async fn sensor_due_again(
    store: &ControlStore,
    location_id: uuid::Uuid,
    earlier_form: &str,
) -> (dagnet_server::scheduler::models::SchedulerState, uuid::Uuid) {
    let mut input = upgrade_snapshot(
        location_id,
        serde_json::json!({"health_orders": {"description": "Refresh orders on overdue ticks",
            "function": "start_orders", "code_hash": "v1", "timeout_seconds": 60,
            "when": {"kind": "platform_event", "kinds": ["tick_overdue"]},
            "minimum_interval_seconds": 1},
            "watch_overdue": {"description": "Note overdue ticks",
            "function": "note_overdue", "code_hash": "v1", "timeout_seconds": 60,
            "when": {"kind": "platform_event", "kinds": ["tick_overdue"]},
            "minimum_interval_seconds": 1}}),
    );
    input.generation = 2;
    crate::snapshots::main::publication::publish_snapshot::publish_snapshot(store, &input)
        .await
        .expect("publish");
    crate::sensors::tests::helpers::append_events(store, 0..1, chrono::Utc::now()).await;
    let (state, _) = SchedulerState::scheduler_cycle::<ProjectScheduler>(
        store,
        dagnet_server::scheduler::models::SchedulerState::new(uuid::Uuid::now_v7()),
    )
    .await
    .expect("the sensor's first check");
    answer_sensor_work(store).await;
    make_sensors_due(store).await;
    let (state, _) = SchedulerState::scheduler_cycle::<ProjectScheduler>(store, state)
        .await
        .expect("the sensor's first check completes");
    execute(store, earlier_form).await;
    tokio::time::sleep(std::time::Duration::from_millis(1_100)).await;
    crate::sensors::tests::helpers::append_events(store, 6..7, chrono::Utc::now()).await;
    make_sensors_due(store).await;
    let trigger_id = serde_json::from_value(
        crate::runs::tests::helpers::rows(
            store,
            "SELECT trigger_id FROM sqb_triggers WHERE kind='sensor' AND name='health_orders'",
            vec![],
        )
        .await[0]["trigger_id"]
            .clone(),
    )
    .expect("sensor ID");
    (state, trigger_id)
}

/// Make every sensor due now.
pub(crate) async fn make_sensors_due(store: &ControlStore) {
    execute(
        store,
        "UPDATE sqb_trigger_state SET next_due_at='2000-01-01T00:00:00Z' \
         WHERE trigger_id IN (SELECT trigger_id FROM sqb_triggers WHERE kind='sensor')",
    )
    .await;
}

/// Answer each sensor tick still waiting on its location as the stand-in function named in its definition would.
pub(crate) async fn answer_sensor_work(store: &ControlStore) {
    let pending = crate::runs::tests::helpers::rows(
        store,
        "SELECT request_json FROM sqb_location_work WHERE completed_at IS NULL \
         AND requested_by='system:sensor'",
        vec![],
    )
    .await;
    for row in pending {
        let evaluation: crate::sensors::types::SensorEvaluationRequest = serde_json::from_value(
            crate::runs::tests::helpers::json_column(&row["request_json"])["work"]["evaluation"]
                .clone(),
        )
        .expect("a sensor tick's location work");
        crate::sensors::tests::helpers::answer_sensor(
            store,
            &evaluation,
            crate::sensors::tests::helpers::stand_in_outcome(&evaluation),
        )
        .await;
    }
}

/// Give `snapshot_id` a `jobs` document in the form an older release published, which no longer decodes.
pub(crate) async fn store_unreadable_jobs(store: &ControlStore, snapshot_id: uuid::Uuid) {
    use dagnet_store::store::main::begin::begin;
    use dagnet_store::store::main::commit::commit;
    use dagnet_store::store::main::compress::compress;
    use dagnet_store::store::main::query::query;
    use dagnet_store::store::models::{Parameter, TransactionMode};

    let body = serde_json::json!({"orders": {"description": "Build orders", "selection": ["orders"],
        "resolved_concurrency": {"limit": 4, "source": "project"}}});
    let hash = format!("{snapshot_id}-jobs-published-before-0004");
    let transaction = begin(store, TransactionMode::Write).await.expect("begin");
    let (transaction, _) = query(
        transaction,
        "INSERT INTO sqb_documents (document_hash, body) VALUES ($1, $2)",
        vec![
            Parameter::Text(hash.clone()),
            Parameter::Bytes(compress(&serde_json::to_vec(&body).expect("JSON")).expect("gzip")),
        ],
    )
    .await
    .expect("store the old document");
    let (transaction, _) = query(
        transaction,
        "DELETE FROM sqb_snapshot_documents WHERE snapshot_id=$1 AND kind='jobs'",
        vec![Parameter::Id(snapshot_id)],
    )
    .await
    .expect("drop the current jobs document");
    let (transaction, _) = query(
        transaction,
        "INSERT INTO sqb_snapshot_documents (snapshot_id, kind, document_hash) VALUES ($1, 'jobs', $2)",
        vec![Parameter::Id(snapshot_id), Parameter::Text(hash)],
    )
    .await
    .expect("point the snapshot at it");
    commit(transaction).await.expect("commit");
}

/// Two jobs, the second waiting for the first, and the group that runs them.
pub(crate) fn group_snapshot(location: uuid::Uuid) -> crate::snapshots::models::SnapshotInput {
    let mut input = crate::runs::tests::helpers::snapshot(location);
    input.nodes.get_mut("orders").expect("orders").definition["deps"] =
        serde_json::json!(["customers"]);
    input.documents.insert(
        "jobs".into(),
        serde_json::json!({
            "staging_job": {"description": "Stage customers", "selection": ["customers"],
                "resolved_concurrency": {"limit": 4}},
            "marts_job": {"description": "Build orders", "selection": ["orders"],
                "resolved_concurrency": {"limit": 4}}
        }),
    );
    input.documents.insert(
        "groups".into(),
        serde_json::json!({"nightly_job_group": {
            "description": "Stage then build orders", "selection": ["customers", "orders"],
            "jobs": {"staging_job": [], "marts_job": ["staging_job"]}
        }}),
    );
    input
}

/// Execute `sql` against the store as it stands, such as to put a stored row in the form an earlier release wrote it.
pub(crate) async fn execute(store: &ControlStore, sql: &str) {
    execute_with(store, sql, vec![]).await;
}

/// Run `sql` with `parameters` in its own write transaction.
pub(crate) async fn execute_with(
    store: &ControlStore,
    sql: &str,
    parameters: Vec<dagnet_store::store::models::Parameter>,
) {
    use dagnet_store::store::main::begin::begin;
    use dagnet_store::store::main::commit::commit;
    use dagnet_store::store::main::query::query;
    use dagnet_store::store::models::TransactionMode;

    let transaction = begin(store, TransactionMode::Write).await.expect("begin");
    let (transaction, _) = query(transaction, sql, parameters).await.expect(sql);
    commit(transaction).await.expect("commit");
}

/// A nightly cron schedule of `orders`.
pub(crate) fn nightly_cron() -> serde_json::Value {
    serde_json::json!({"nightly_orders": {"description": "Refresh orders nightly", "job_key": "orders",
        "schedule": {"kind": "cron", "expression": "0 0 * * *", "timezone": "UTC"}}})
}

/// A calendar schedule of `orders` at `days`, then far in the future.
pub(crate) fn nightly_calendar(days: &[i64]) -> serde_json::Value {
    let times: Vec<String> = days
        .iter()
        .map(|day| crate::scheduler::tests::contracts::ticks::helpers::calendar_text(*day))
        .chain(["2030-01-01T00:00:00Z".to_owned()])
        .collect();
    serde_json::json!({"nightly_orders": {"description": "Refresh orders on business days", "job_key": "orders",
        "starts_at": crate::scheduler::tests::contracts::ticks::helpers::calendar_text(0),
        "schedule": {"kind": "calendar", "times": times, "refresh_at": "2029-01-01T00:00:00Z"}}})
}

/// The calendar times days 0 to 2 that the republish drops, as the live problems list them.
pub(crate) fn dropped_days_problem() -> String {
    format!(
        "nightly_orders: {}, {}, {}",
        crate::scheduler::tests::contracts::ticks::helpers::calendar_text(0),
        crate::scheduler::tests::contracts::ticks::helpers::calendar_text(1),
        crate::scheduler::tests::contracts::ticks::helpers::calendar_text(2)
    )
}

/// A scheduler on `backend` renewing its lease every renewal interval while another transaction holds the writer lock for `hold`: whether each renewal succeeded within that interval, and whether the scheduler still leads once the writer commits; `None` without the backend.
pub(crate) async fn renewals_while_writer_held(
    backend: Backend,
    hold: std::time::Duration,
) -> Option<(Vec<bool>, bool)> {
    let test_store = open_test_store(backend).await?;
    let store = &test_store.store;
    migrate_store(store).await.expect("migrate");
    let lease = acquire_lease(store, (Uuid::now_v7(), None))
        .await
        .expect("elect")
        .expect("leader");
    let interval = std::time::Duration::from_secs(RENEW_INTERVAL_SECONDS);
    let writer = crate::control_store::tests::store_helpers::hold_writer(store).await;
    let renewals = async {
        let mut renewed: Vec<bool> = Vec::new();
        for _ in 0..hold.as_secs().div_ceil(RENEW_INTERVAL_SECONDS) {
            tokio::time::sleep(interval).await;
            renewed.push(matches!(
                tokio::time::timeout(interval, renew_lease(store, &lease)).await,
                Ok(Ok(_))
            ));
        }
        renewed
    };
    let release = async {
        tokio::time::sleep(hold).await;
        crate::control_store::tests::store_helpers::release_writer(writer).await;
    };
    let (renewed, ()) = tokio::join!(Box::pin(renewals), Box::pin(release));
    let leads = check_lease(
        begin(store, TransactionMode::Write).await.expect("begin"),
        &lease,
        dagnet_store::store::models::LeaseStep {
            name: "checking the lease",
            run_id: None,
        },
    )
    .await
    .map(drop)
    .is_ok();
    close_test_store(test_store).await;
    Some((renewed, leads))
}

/// A scheduler on `backend` renewing its lease while another session holds the lease row, as a standby's takeover attempt does until its transaction ends: whether that renewal fails as an outage the scheduler waits out rather than one that stops the server, and whether the next renewal succeeds once the row is free; `None` without the backend.
pub(crate) async fn renewal_while_lease_row_held(backend: Backend) -> Option<(bool, bool)> {
    use dagnet_store::causes::main::control_outage::control_outage;

    let test_store = open_test_store(backend).await?;
    let store = &test_store.store;
    migrate_store(store).await.expect("migrate");
    let lease = acquire_lease(store, (Uuid::now_v7(), None))
        .await
        .expect("elect")
        .expect("leader");
    let ControlStore::Postgres(pool) = store else {
        unreachable!()
    };
    let mut holder = pool.begin().await.expect("another session begins");
    sqlx_core::query::query(
        "SELECT holder FROM sqb_scheduler_lease WHERE name='scheduler' FOR UPDATE",
    )
    .execute(&mut *holder)
    .await
    .expect("another session holds the lease row");
    let outage = renew_lease(store, &lease)
        .await
        .err()
        .is_some_and(|error| control_outage(&error));
    holder.commit().await.expect("the other session commits");
    let renewed = renew_lease(store, &lease).await.is_ok();
    close_test_store(test_store).await;
    Some((outage, renewed))
}
