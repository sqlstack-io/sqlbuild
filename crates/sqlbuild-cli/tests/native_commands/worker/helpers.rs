//! Privileged test operators stay separate from the API-only worker session.

use sqlbuild_orchestration::runs::models::SqlRunHost;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use serde_json::{Value, json};
use sqlbuild_core::process_environment::constants::RUN_TOKEN_VARIABLE;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use dagnet_auth::credentials::main::locations::create_location::create_location;
use dagnet_auth::credentials::main::tokens::issue_token::issue_token;
use dagnet_auth::credentials::main::tokens::revoke_token::revoke_token;
use dagnet_auth::credentials::models::{AuditContext, CredentialScope, IssuedToken};
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::{NodeOutcome, RunReasonCode};
use dagnet_server::scheduler::main::run_scheduler::run_scheduler;
use dagnet_server::scheduler::models::SchedulerState;
use dagnet_server::scheduler::types::RunSandboxWorker;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use sqlbuild_orchestration::control_store::main::open_store::open_store;
use sqlbuild_orchestration::runs::models::{RunChange, RunChangeRequest};
use sqlbuild_orchestration::snapshots::main::publication::publish_snapshot::publish_snapshot;
use sqlbuild_orchestration::snapshots::models::{SnapshotInput, SnapshotNode};
use sqlbuild_orchestration::worker::main::connect_worker::connect_worker;
use sqlbuild_orchestration::worker::main::start_worker::start_worker;
use sqlbuild_orchestration::worker::models::{WorkerClient, WorkerSession};
use uuid::Uuid;

use crate::admin_helpers::{administer, invoke_admin};
use crate::helpers::{api_ready, isolated_binary, start_control};
use crate::test_types::TestControl;
use crate::worker::test_types::{
    FakeDocker, LaunchHarness, LaunchRetryTestCase, LeaseCapture, WorkerControl,
};

impl RunSandboxWorker for LeaseCapture {
    async fn poll(
        &mut self,
        _store: &ControlStore,
        lease: Option<&SchedulerLease>,
    ) -> Result<(), ControlError> {
        if let Some(lease) = lease {
            self.lease
                .take()
                .expect("first scheduler lease")
                .send(lease.clone())
                .expect("lease receiver");
            self.shutdown.send(true).expect("scheduler shutdown");
        }
        Ok(())
    }

    async fn shutdown(
        &mut self,
        _store: &ControlStore,
        _lease: Option<&SchedulerLease>,
    ) -> Result<(), ControlError> {
        Ok(())
    }
}

pub(crate) async fn start_claimed_worker(
    control: &TestControl,
    url: &str,
) -> (WorkerSession, WorkerControl) {
    let (worker, baseline, token) = claim_worker_run(control, None).await;
    change_run::<SqlRunHost>(
        &worker.store,
        RunAuthority::Scheduler(&worker.lease),
        &RunChangeRequest {
            event_id: Uuid::now_v7(),
            run_id: worker.identity.0,
            claim_id: Some(worker.identity.1),
            change: RunChange::Launched { container_id: None },
        },
    )
    .await
    .expect("launched worker");
    let client = connect_worker(url, &token.bearer, worker.identity).expect("worker connection");
    let session = start_worker(&client, &baseline)
        .await
        .expect("verified worker");
    (session, worker)
}

pub(crate) async fn claim_worker_run(
    control: &TestControl,
    image_id: Option<&str>,
) -> (WorkerControl, SnapshotInput, IssuedToken) {
    let (store, context, baseline, run_id) = queue_worker_run(control, image_id).await;
    let location_id = baseline.location_id;
    let (lease_sender, lease_receiver) = tokio::sync::oneshot::channel();
    let (shutdown, signal) = tokio::sync::watch::channel(false);
    tokio::time::timeout(
        Duration::from_secs(5),
        Box::pin(run_scheduler::<
            sqlbuild_orchestration::scheduler::models::ProjectScheduler,
        >(
            &store,
            SchedulerState::new(Uuid::now_v7()),
            signal,
            LeaseCapture {
                lease: Some(lease_sender),
                shutdown,
            },
        )),
    )
    .await
    .expect("scheduler acquires leadership promptly")
    .expect("scheduler shutdown");
    let lease = lease_receiver.await.expect("public scheduler leadership");
    let claim = claim_next_run::<SqlRunHost>(
        &store,
        &lease,
        &BTreeMap::new(),
        Some((location_id, "development")),
    )
    .await
    .expect("claim")
    .expect("queued work");
    assert_eq!(claim.request.priority, -3);
    assert_eq!(
        claim.request.settings.get("full_refresh"),
        Some(&serde_json::json!(true))
    );
    let identity = (run_id, claim.claim_id);
    let token = issue_token(
        &store,
        &context,
        CredentialScope::Run {
            run_id,
            claim_id: identity.1,
        },
        (SystemTime::now() + Duration::from_secs(3600)).into(),
    )
    .await
    .expect("run-scoped token");
    (
        WorkerControl {
            store,
            context,
            lease,
            token_id: token.identity.token_id,
            identity,
        },
        baseline,
        token,
    )
}

/// A published snapshot of location `orders` pinned to `image_id`, and a queued run of its `daily_orders` job that a person requested.
pub(crate) async fn queue_worker_run(
    control: &TestControl,
    image_id: Option<&str>,
) -> (ControlStore, AuditContext, SnapshotInput, Uuid) {
    let path = control.directory.path().join(".sqlbuild/control.sqlite3");
    let store = open_store(path.to_str().expect("test database path"))
        .await
        .expect("native control store");
    let context = AuditContext {
        actor: "test-admin".into(),
        granting_role: "admin".into(),
        request_id: Uuid::now_v7(),
        ip_address: None,
    };
    let location_id = create_location(&store, "orders", &context)
        .await
        .expect("location");
    let baseline = SnapshotInput {
        location_id,
        target: "development".into(),
        generation: 1,
        git_revision: None,
        git_dirty: false,
        git_author: None,
        image_id: image_id.map(str::to_owned),
        environment_hash: "orders-environment".into(),
        sqb_version: env!("CARGO_PKG_VERSION").into(),
        nodes: BTreeMap::from([(
            "orders".into(),
            SnapshotNode {
                kind: "model".into(),
                definition: serde_json::json!({"materialization": "table"}),
                raw_sql: Some("select 1 as id".into()),
                compiled_sql: Some("select 1 as id".into()),
                python_source: None,
            },
        )]),
        documents: BTreeMap::from([(
            "jobs".into(),
            serde_json::json!({"daily_orders": {
                "description": "Build orders", "selection": ["orders"], "settings": {"full_refresh": true}
            }}),
        )]),
    };
    publish_snapshot(&store, &baseline).await.expect("snapshot");
    let run_id = Uuid::now_v7();
    let location = location_id.to_string();
    let run = run_id.to_string();
    let arguments = [
        "request-run",
        &location,
        "daily_orders",
        "--target",
        "development",
        "--run-id",
        &run,
        "--priority",
        "-3",
        "--reason",
        "Refresh orders",
    ];
    let requested = administer(control, &arguments);
    assert_eq!(requested["run_id"], run);
    assert_eq!(requested["applied"], true);
    assert_eq!(administer(control, &arguments)["applied"], false);
    let connection = rusqlite::Connection::open(&path).expect("audit connection");
    let count: i64 = connection.query_row(
        "SELECT COUNT(*) FROM sqb_security_audit WHERE action='job.run_requested' AND actor='local-control-store-owner' AND granting_role='control-store-owner' AND json_extract(scope_json,'$.run_id')=?1",
        [&run], |row| row.get(0)).expect("trusted manual request audit");
    assert_eq!(count, 1);
    drop(connection);
    (store, context, baseline, run_id)
}

pub(crate) fn cancel_worker(worker: WorkerControl, control: &mut TestControl) {
    let event_id = Uuid::now_v7().to_string();
    let run_id = worker.identity.0.to_string();
    let arguments = [
        "cancel-run",
        &run_id,
        "--event-id",
        &event_id,
        "--reason",
        "Stop the orders build",
    ];
    let forced_early = invoke_admin(control, &[&arguments[..], &["--force"]].concat());
    assert!(!forced_early.status.success(), "a force needs a cancel");
    assert!(
        String::from_utf8_lossy(&forced_early.stderr)
            .contains("only a run being cancelled can be forced; cancel it first"),
        "{}",
        String::from_utf8_lossy(&forced_early.stderr)
    );
    let applied = administer(control, &arguments);
    assert_eq!(applied["run_id"], run_id);
    assert_eq!(applied["event_id"], event_id);
    assert_eq!(applied["applied"], true);
    assert_eq!(administer(control, &arguments)["applied"], false);
    let connection =
        rusqlite::Connection::open(control.directory.path().join(".sqlbuild/control.sqlite3"))
            .expect("observe durable cancellation audit");
    connection
        .query_row(
            "SELECT actor, granting_role, scope_json, before_json, after_json FROM sqb_security_audit WHERE event_id=?1 AND action='run.cancel_requested'",
            [&event_id],
            |row| {
                let actor: String = row.get(0)?;
                let role: String = row.get(1)?;
                let scope: String = row.get(2)?;
                let before: String = row.get(3)?;
                let after: String = row.get(4)?;
                let scope: serde_json::Value = serde_json::from_str(&scope).expect("audit scope");
                let before: serde_json::Value = serde_json::from_str(&before).expect("before state");
                let after: serde_json::Value = serde_json::from_str(&after).expect("after state");
                assert_eq!(actor, "local-control-store-owner");
                assert_eq!(role, "control-store-owner");
                assert_eq!(scope["run_id"], run_id);
                assert_eq!(scope["target"], "development");
                assert!(scope["location_id"].is_string());
                assert_eq!(before["status"], "running");
                assert!(before["cancel_requested_at"].is_null());
                assert_eq!(after["status"], "running");
                assert!(after["cancel_requested_at"].is_string());
                assert_eq!(after["reason"], "Stop the orders build");
                Ok(())
            },
        )
        .expect("same-transaction operator history");
    let claims: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqb_write_claims WHERE run_id=?1",
            [&run_id],
            |row| row.get(0),
        )
        .expect("physical claims after cancellation request");
    assert_eq!(
        claims, 1,
        "cancellation is not proof of physical termination"
    );
    let force_id = Uuid::now_v7().to_string();
    let forced = administer(
        control,
        &[
            "cancel-run",
            &run_id,
            "--event-id",
            &force_id,
            "--reason",
            "The orders build ignores its cancel",
            "--force",
        ],
    );
    assert_eq!(forced["applied"], true);
    let audited: (String, String) = connection
        .query_row(
            "SELECT json_extract(after_json, '$.forced'), json_extract(after_json, '$.reason') FROM sqb_security_audit WHERE event_id=?1 AND action='run.force_cancel_requested'",
            [&force_id],
            |row| Ok((row.get::<_, i64>(0)?.to_string(), row.get(1)?)),
        )
        .expect("forced cancel audit");
    assert_eq!(
        audited,
        (
            "1".to_owned(),
            "The orders build ignores its cancel".to_owned()
        )
    );
}

pub(crate) fn revoke_worker(worker: WorkerControl, _control: &mut TestControl) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("independent operator runtime");
    assert!(
        runtime
            .block_on(revoke_token(
                &worker.store,
                &worker.context,
                worker.token_id
            ))
            .expect("revoke worker credential")
    );
}

pub(crate) fn disconnect_worker(_worker: WorkerControl, control: &mut TestControl) {
    control.child.kill().expect("stop API process");
    control.child.wait().expect("reap API process");
}

/// A scheduler process whose Docker launcher for `location` talks to the container API at `docker`'s socket, with `docker`'s extra launcher TOML, or to no API without it.
pub(crate) fn start_recovery_scheduler(
    control: &TestControl,
    url: &str,
    (location, docker): (&str, Option<(&std::path::Path, &str)>),
) -> TestControl {
    let directory = tempfile::tempdir().expect("recovery scheduler logs");
    let configuration = directory.path().join("server.toml");
    let unanswered = directory.path().join("docker.sock");
    let (socket, extra) = docker.unwrap_or((&unanswered, ""));
    let launcher = format!(
        "[[sandbox_workers.docker]]\nlocation = {}\ntarget = \"development\"\nserver_url = {}\nslots = 1\nsocket = {}\nlocation_container = \"orders-location\"\nexecutable = \"sqb\"\n{extra}",
        serde_json::json!(location),
        serde_json::json!(url),
        serde_json::json!(socket),
    );
    std::fs::write(&configuration, launcher).expect("Docker scope configuration");
    let stderr = directory.path().join("scheduler.log");
    let child = Command::new(isolated_binary(directory.path()))
        .args([
            "scheduler",
            "--database-env",
            "SQLBUILD_RECOVERY_TEST_STORE",
            "--config",
        ])
        .arg(configuration)
        .current_dir(directory.path())
        .env("PATH", "")
        .env("RUST_MIN_STACK", SCHEDULER_TEST_STACK.to_string())
        .env(
            "SQLBUILD_RECOVERY_TEST_STORE",
            control.directory.path().join(".sqlbuild/control.sqlite3"),
        )
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&stderr).expect("scheduler stderr"))
        .spawn()
        .expect("replacement scheduler");
    TestControl {
        child,
        directory,
        stderr,
    }
}

pub(crate) async fn wait_for_worker_log(control: &mut TestControl, expected: &str) {
    tokio::time::timeout(Duration::from_secs(5), async {
        for _ in 0..250 {
            let log = std::fs::read_to_string(&control.stderr).expect("worker supervision log");
            assert!(
                control
                    .child
                    .try_wait()
                    .expect("scheduler status")
                    .is_none(),
                "{log}"
            );
            let Some(_) = log.find(expected) else {
                tokio::time::sleep(Duration::from_millis(20)).await;
                continue;
            };
            return;
        }
        panic!("worker supervision exhausted readiness attempts");
    })
    .await
    .expect("worker supervision phase completes");
}

/// Permits enough that a gate never holds a request in a test.
pub(crate) const UNHELD: usize = 1 << 20;

/// The scheduler's worker stack in these tests, a quarter of what it runs with.
// A launch path that grows toward the real limit overflows here first.
const SCHEDULER_TEST_STACK: usize = 2 << 20;

/// The full sha256 image ID the run's snapshot pins.
const IMAGE_ID: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// How the run ended once `test_case.arrange` set up, the scheduler launched it through `test_case`'s container API and `test_case.drive` played its part: its status, its reason code, the launch retries and interrupted launches it recorded, its container's starts, and whether the container was left running; and the scheduler's log, with the run's ID written as `<run>`.
pub(crate) fn launched_run(
    test_case: &LaunchRetryTestCase,
) -> ((String, Option<String>, i64, usize, bool), String) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("launch test runtime");
    let mut control = start_control(&["server", "--port", "0", "--no-scheduler"]);
    let url = runtime.block_on(api_ready(&mut control));
    let (_store, _, baseline, run_id) =
        runtime.block_on(queue_worker_run(&control, Some(IMAGE_ID)));
    let sockets = tempfile::tempdir().expect("container API socket directory");
    let socket = sockets.path().join("docker.sock");
    let docker = Arc::new(Mutex::new(FakeDocker {
        inspect: test_case.inspect.iter().copied().collect(),
        create: test_case.create.iter().copied().collect(),
        start: test_case.start.iter().copied().collect(),
        start_gate: Arc::new(tokio::sync::Semaphore::new(test_case.prompt_starts)),
        inspects: 0,
        inspect_gate: Arc::new(tokio::sync::Semaphore::new(test_case.prompt_inspects)),
        created: None,
        starts: 0,
        running: false,
        inspect_down: false,
        name: None,
    }));
    let connection =
        rusqlite::Connection::open(control.directory.path().join(".sqlbuild/control.sqlite3"))
            .expect("observe the run");
    connection
        .busy_timeout(Duration::from_secs(5))
        .expect("database contention timeout");
    (test_case.arrange)(
        &connection,
        &mut docker.lock().expect("container API state"),
        run_id,
    );
    let listener = runtime
        .block_on(async { tokio::net::UnixListener::bind(&socket).expect("container API socket") });
    let application = fake_docker(docker.clone());
    drop(runtime.spawn(async move { axum::serve(listener, application).await }));
    let mut scheduler =
        start_recovery_scheduler(&control, &url, ("orders", Some((&socket, test_case.retry))));
    let harness = LaunchHarness {
        runtime,
        control,
        scheduler_log: scheduler.stderr.clone(),
        url,
        connection,
        docker,
        run_id,
        baseline,
    };
    (test_case.drive)(&harness);
    let ended = wait_until(&harness, |harness| {
        !matches!(
            run_status(harness).as_str(),
            "queued" | "launched" | "running"
        )
    });
    // The scheduler logs a run it failed just after the status commits, so the log is read once that line is in.
    let failed_line = format!("Run {} ended failed", harness.run_id);
    wait_until(&harness, |harness| {
        run_status(harness) != "failed"
            || std::fs::read_to_string(&scheduler.stderr)
                .is_ok_and(|log| log.contains(&failed_line))
    });
    let log = std::fs::read_to_string(&scheduler.stderr).unwrap_or_default();
    let scheduler_exit = scheduler.child.try_wait().expect("scheduler state");
    drop(scheduler.child.kill());
    drop(scheduler.child.wait());
    let LaunchHarness {
        mut control,
        connection,
        docker,
        ..
    } = harness;
    drop(control.child.kill());
    drop(control.child.wait());
    assert!(
        ended,
        "{}: the run never ended:\n{log}",
        test_case.description
    );
    assert!(
        scheduler_exit.is_none(),
        "{}: the scheduler stopped ({scheduler_exit:?}):\n{log}",
        test_case.description
    );
    let run = run_id.to_string();
    let (status, reason_code): (String, Option<String>) = connection
        .query_row(
            "SELECT r.status, (SELECT json_extract(e.payload, '$.change.change.reason_code') FROM recall_events e \
             WHERE e.run_id=r.run_id AND e.event_type='run_terminated') FROM sqb_runs r WHERE r.run_id=?1",
            [&run],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("run outcome");
    let docker = docker.lock().expect("container API state");
    (
        (
            status,
            reason_code,
            retries(&connection, &run),
            docker.starts,
            docker.running,
        ),
        log.replace(&run, "<run>"),
    )
}

/// A launch the test leaves to the scheduler.
pub(crate) fn leave_launch(_harness: &LaunchHarness) {}

/// Nothing set up before the scheduler starts.
pub(crate) fn arrange_nothing(_: &rusqlite::Connection, _: &mut FakeDocker, _: Uuid) {}

/// Recording a run's launch fences the scheduler until a launch of it was interrupted, as another leader taking over between the claim and the launch does once.
pub(crate) fn fence_first_launch(connection: &rusqlite::Connection, _: &mut FakeDocker, _: Uuid) {
    fence_launches(
        connection,
        "NOT EXISTS (SELECT 1 FROM recall_events WHERE event_type='run_launch_interrupted')",
    );
}

/// Recording any launch of a run fences the scheduler, so every launch is interrupted before its container starts.
pub(crate) fn fence_every_launch(connection: &rusqlite::Connection, _: &mut FakeDocker, _: Uuid) {
    fence_launches(connection, "1");
}

/// While `condition` holds, the transaction recording a run's launch moves the scheduler lease to a new epoch, so the scheduler finds itself fenced and the transaction rolls back with the lease unchanged.
fn fence_launches(connection: &rusqlite::Connection, condition: &str) {
    connection
        .execute_batch(&format!(
            "CREATE TRIGGER fence_launch BEFORE INSERT ON recall_events \
             WHEN NEW.event_type='run_launched' AND ({condition}) \
             BEGIN UPDATE sqb_scheduler_lease SET epoch=epoch+1; END;"
        ))
        .expect("fence recording a launch");
}

/// Recording a run's launch fences the scheduler until a launch of it was interrupted, and the run's container exists but never started, holding a credential the relaunch revokes, as a launch interrupted between its create and its start leaves it.
pub(crate) fn fence_first_launch_beside_created_container(
    connection: &rusqlite::Connection,
    docker: &mut FakeDocker,
    run_id: Uuid,
) {
    fence_first_launch(connection, docker, run_id);
    docker.created = Some(json!({
        "Labels": {"io.sqlbuild.claim-id": Uuid::new_v5(&run_id, b"run_claimed").to_string()},
        "Image": IMAGE_ID,
        "Env": [format!("{RUN_TOKEN_VARIABLE}=revoked-by-the-relaunch")],
    }));
}

/// Recording a run's launch fences the scheduler until a launch of it was interrupted, and the scheduler's first lease renewal after the claim lets the lease lapse, once, so the scheduler fails its next renewal and polls without a lease before it takes the lease again.
pub(crate) fn lapse_lease_after_claim(
    connection: &rusqlite::Connection,
    docker: &mut FakeDocker,
    run_id: Uuid,
) {
    fence_first_launch(connection, docker, run_id);
    connection
        .execute_batch(
            "CREATE TABLE lease_lapsed (lapsed INTEGER); \
             CREATE TRIGGER lapse_lease AFTER UPDATE OF expires_at ON sqb_scheduler_lease \
             WHEN EXISTS (SELECT 1 FROM recall_events WHERE event_type='run_claimed') \
             AND NOT EXISTS (SELECT 1 FROM lease_lapsed) \
             BEGIN INSERT INTO lease_lapsed VALUES (1); \
             UPDATE sqb_scheduler_lease SET expires_at='2000-01-01T00:00:00.000000Z'; END;",
        )
        .expect("lapse the lease after the claim");
}

/// The run's container exists and already ran to its end, as an earlier attempt's would have.
pub(crate) fn leave_ran_container(_: &rusqlite::Connection, docker: &mut FakeDocker, run_id: Uuid) {
    docker.created = Some(json!({
        "Labels": {"io.sqlbuild.claim-id": Uuid::new_v5(&run_id, b"run_claimed").to_string()},
        "Image": IMAGE_ID,
        "Env": [],
    }));
    docker.starts = 1;
}

/// Once the scheduler starts the worker's container, run its run as the worker would and stop the container.
pub(crate) fn finish_launched_run(harness: &LaunchHarness) {
    assert!(
        wait_until(harness, |harness| {
            harness.docker.lock().expect("container API state").running
        }),
        "the worker's container never started"
    );
    play_worker(harness);
    harness.docker.lock().expect("container API state").running = false;
}

/// Finish the run as its worker would, then see cleanup remove its container.
pub(crate) fn finish_and_see_removed(harness: &LaunchHarness) {
    finish_launched_run(harness);
    assert!(
        wait_until(harness, |harness| harness
            .docker
            .lock()
            .expect("container API state")
            .created
            .is_none()),
        "the finished run's container was never removed"
    );
}

/// Once the run failed, see cleanup remove its container.
pub(crate) fn see_failed_container_removed(harness: &LaunchHarness) {
    assert!(
        wait_until(harness, |harness| run_status(harness) == "failed"
            && harness
                .docker
                .lock()
                .expect("container API state")
                .created
                .is_none()),
        "the failed run's container was never removed"
    );
}

/// Once the run failed and the scheduler swept its finished containers, its container is still there.
pub(crate) fn see_failed_container_kept(harness: &LaunchHarness) {
    assert!(
        wait_until(harness, |harness| run_status(harness) == "failed"),
        "the run never failed"
    );
    std::thread::sleep(Duration::from_secs(3));
    assert!(
        harness
            .docker
            .lock()
            .expect("container API state")
            .created
            .is_some(),
        "the failed run's container was removed within its retention"
    );
}

/// Run the created container's run as its worker would, whether or not the container runs.
fn play_worker(harness: &LaunchHarness) {
    let container: Value = harness
        .docker
        .lock()
        .expect("container API state")
        .created
        .clone()
        .expect("the started container's create body");
    harness.runtime.block_on(finish_as_worker(
        &harness.url,
        (harness.run_id, &container),
        &harness.baseline,
    ));
}

/// While the container API holds the answer to the worker's start, the worker runs its whole run; the API then answers, and the scheduler polls a few times more.
pub(crate) fn finish_before_start_answers(harness: &LaunchHarness) {
    finish_launched_run(harness);
    harness
        .docker
        .lock()
        .expect("container API state")
        .start_gate
        .add_permits(1);
    std::thread::sleep(Duration::from_secs(3));
}

/// While the scheduler stops the container of a launch out of attempts, checking the container first, the worker runs its whole run; the check then answers, and the scheduler polls a few times more.
pub(crate) fn finish_while_launch_gives_up(harness: &LaunchHarness) {
    wait_for_inspects(harness, 1);
    play_worker(harness);
    let_inspects(harness, UNHELD);
    std::thread::sleep(Duration::from_secs(3));
}

/// A person cancels a waiting launch while the scheduler checks its container with what it saw before the cancel; on its next check, made after it saw the cancel, a worker that passed its own cancel check just before the cancel starts and stops cancelled before the check answers, and the scheduler polls a few times more.
pub(crate) fn finish_while_cancel_ends_launch(harness: &LaunchHarness) {
    wait_for_inspects(harness, 1);
    cancel(harness);
    let_inspects(harness, 1);
    wait_for_inspects(harness, 2);
    let container: Value = harness
        .docker
        .lock()
        .expect("container API state")
        .created
        .clone()
        .expect("the worker container's create body");
    let (client, claim_id) = container_worker(&harness.url, (harness.run_id, &container));
    harness.runtime.block_on(async {
        client
            .report(
                Uuid::new_v5(&claim_id, b"worker-started"),
                RunChange::Started,
            )
            .await
            .expect("worker starts the run");
        client
            .report(
                Uuid::new_v5(&claim_id, b"launch-test-cancelled"),
                RunChange::Finished {
                    outcome: RunOutcome::Cancelled,
                    reason: "the worker saw the cancel".into(),
                    reason_code: Some(RunReasonCode::Cancelled),
                    exit_code: None,
                    help: None,
                },
            )
            .await
            .expect("worker reports the cancel");
    });
    let_inspects(harness, UNHELD);
    std::thread::sleep(Duration::from_secs(3));
}

/// While the container API can't inspect the worker container, the worker runs its whole run in the container a lost start answer started; the scheduler must keep watching that container once the API answers again, and the container then stops.
pub(crate) fn finish_while_inspection_fails(harness: &LaunchHarness) {
    let run = harness.run_id.to_string();
    assert!(
        wait_until(harness, |harness| retries(&harness.connection, &run) > 0),
        "the launch never waited"
    );
    harness
        .docker
        .lock()
        .expect("container API state")
        .inspect_down = true;
    play_worker(harness);
    std::thread::sleep(Duration::from_secs(3));
    let inspected: usize = {
        let mut docker = harness.docker.lock().expect("container API state");
        docker.inspect_down = false;
        docker.inspects
    };
    assert!(
        wait_until(harness, |harness| {
            harness.docker.lock().expect("container API state").inspects > inspected
        }),
        "the scheduler stopped watching the running container of a run that ended while its launch waited"
    );
    harness.docker.lock().expect("container API state").running = false;
}

/// While the API can't inspect the container a held start answer already started, the start answers 500 and the launch gives up, so its stop fails; the scheduler must keep watching that container once the API answers again, and stop watching once it stops.
pub(crate) fn give_up_while_stop_fails(harness: &LaunchHarness) {
    {
        let mut docker = harness.docker.lock().expect("container API state");
        docker.inspect_down = true;
        docker.start_gate.add_permits(1);
    }
    assert!(
        wait_until(harness, |harness| run_status(harness) == "failed"),
        "the launch never gave up; the scheduler logged:\n{}",
        std::fs::read_to_string(&harness.scheduler_log).unwrap_or_default()
    );
    std::thread::sleep(Duration::from_secs(3));
    let inspected: usize = {
        let mut docker = harness.docker.lock().expect("container API state");
        docker.inspect_down = false;
        docker.inspects
    };
    assert!(
        wait_until(harness, |harness| {
            harness.docker.lock().expect("container API state").inspects > inspected
        }),
        "the scheduler stopped watching the running container of a launch that gave up without stopping it"
    );
    harness.docker.lock().expect("container API state").running = false;
    std::thread::sleep(Duration::from_secs(3));
    let stopped: usize = harness.docker.lock().expect("container API state").inspects;
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(
        harness.docker.lock().expect("container API state").inspects,
        stopped,
        "the scheduler kept watching a container it saw stopped"
    );
}

/// Wait until the scheduler has inspected the worker container `count` times.
fn wait_for_inspects(harness: &LaunchHarness, count: usize) {
    assert!(
        wait_until(harness, |harness| {
            harness.docker.lock().expect("container API state").inspects >= count
        }),
        "the scheduler never inspected the worker container {count} times"
    );
}

/// Let `permits` more inspects of the worker container answer.
fn let_inspects(harness: &LaunchHarness, permits: usize) {
    harness
        .docker
        .lock()
        .expect("container API state")
        .inspect_gate
        .add_permits(permits);
}

/// Once the launch waits for the container API, a person cancels the run.
pub(crate) fn cancel_waiting_launch(harness: &LaunchHarness) {
    let run = harness.run_id.to_string();
    assert!(
        wait_until(harness, |harness| retries(&harness.connection, &run) > 0),
        "the launch never waited"
    );
    cancel(harness);
}

/// A person cancels the run.
fn cancel(harness: &LaunchHarness) {
    let run = harness.run_id.to_string();
    let event_id = Uuid::now_v7().to_string();
    let applied = administer(
        &harness.control,
        &[
            "cancel-run",
            &run,
            "--event-id",
            &event_id,
            "--reason",
            "Stop the orders build",
        ],
    );
    assert_eq!(applied["applied"], true);
}

/// Whether `reached` held within 30 s, checked every 100 ms.
fn wait_until(harness: &LaunchHarness, reached: impl Fn(&LaunchHarness) -> bool) -> bool {
    (0..300).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        reached(harness)
    })
}

/// The run's status.
fn run_status(harness: &LaunchHarness) -> String {
    harness
        .connection
        .query_row(
            "SELECT status FROM sqb_runs WHERE run_id=?1",
            [harness.run_id.to_string()],
            |row| row.get(0),
        )
        .expect("run status")
}

/// The launch retries and interrupted launches the run recorded.
fn retries(connection: &rusqlite::Connection, run: &str) -> i64 {
    connection
        .query_row(
            "SELECT COUNT(*) FROM recall_events WHERE run_id=?1 AND event_type IN ('run_launch_retrying','run_launch_interrupted')",
            [run],
            |row| row.get(0),
        )
        .expect("launch retries")
}

/// The created container's worker connection, from the token its environment carries and its claim label, and its claim.
fn container_worker(url: &str, (run_id, container): (Uuid, &Value)) -> (WorkerClient, Uuid) {
    let token: &str = container["Env"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .find_map(|entry| entry.strip_prefix(&format!("{RUN_TOKEN_VARIABLE}=")))
        .expect("run token in the worker's environment");
    let claim_id: Uuid = container["Labels"]["io.sqlbuild.claim-id"]
        .as_str()
        .and_then(|claim| claim.parse().ok())
        .expect("claim label on the worker container");
    (
        connect_worker(url, token, (run_id, claim_id)).expect("worker connection"),
        claim_id,
    )
}

/// Run the started container's run as its worker would: connect, start, build `orders` and finish successfully.
async fn finish_as_worker(
    url: &str,
    (run_id, container): (Uuid, &Value),
    baseline: &SnapshotInput,
) {
    let (client, claim_id) = container_worker(url, (run_id, container));
    let session = start_worker(&client, baseline)
        .await
        .expect("worker starts the run");
    client
        .report(
            Uuid::new_v5(&claim_id, b"launch-test-orders"),
            RunChange::NodeFinished {
                node_key: "orders".into(),
                outcome: NodeOutcome::Success,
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
            },
        )
        .await
        .expect("worker reports its node");
    client
        .report(
            Uuid::new_v5(&claim_id, b"launch-test-finished"),
            RunChange::Finished {
                outcome: RunOutcome::Success,
                reason: "the orders build completed".into(),
                reason_code: None,
                exit_code: Some(0),
                help: None,
            },
        )
        .await
        .expect("worker reports success");
    drop(session);
}

/// A Docker API that answers from `docker`'s state: the location container's inspect and the worker's create and start fail as told, and the worker container runs once started.
fn fake_docker(docker: Arc<Mutex<FakeDocker>>) -> axum::Router {
    axum::Router::new()
        .route("/_ping", get(|| async { "OK" }))
        .route("/containers/orders-location/json", get(inspect_location))
        .route("/containers/json", get(list_containers))
        .route("/containers/create", post(create_container))
        .route("/containers/{name}/start", post(start_container))
        .route("/containers/{name}/kill", post(kill_container))
        .route("/containers/{name}/json", get(inspect_container))
        .route("/containers/{name}", delete(remove_container))
        .with_state(docker)
}

async fn inspect_location(State(docker): State<Arc<Mutex<FakeDocker>>>) -> Response {
    let status = take(
        &mut docker.lock().expect("container API state").inspect,
        200,
    );
    (
        status,
        axum::Json(json!({
            "Config": {"WorkingDir": "/project", "Env": [], "User": ""},
            "HostConfig": {},
        })),
    )
        .into_response()
}

/// The worker container's ID, in the form cleanup accepts.
const CONTAINER_ID: &str = "0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0";

/// What a create the API refuses says, as Docker does for an image it can't use.
const REFUSED_CREATE: &str = "invalid reference format: repository name must be lowercase";

async fn create_container(
    State(docker): State<Arc<Mutex<FakeDocker>>>,
    Query(query): Query<BTreeMap<String, String>>,
    body: Bytes,
) -> Response {
    let mut docker = docker.lock().expect("container API state");
    docker.name.clone_from(&query.get("name").cloned());
    let status = take(&mut docker.create, 201);
    let kept = status == StatusCode::CONFLICT;
    let refused = status.is_client_error() && !kept;
    docker.created = docker
        .created
        .take()
        .filter(|_| kept)
        .or_else(|| serde_json::from_slice(&body).ok())
        .filter(|_| !refused);
    let answer = [
        json!({"Id": CONTAINER_ID}),
        json!({"message": REFUSED_CREATE}),
    ];
    (status, axum::Json(answer[usize::from(refused)].clone())).into_response()
}

/// The worker's container once it ran and stopped, as cleanup lists finished containers; Docker may list an exit later than its wait answers, so callers allow for a late removal.
async fn list_containers(State(docker): State<Arc<Mutex<FakeDocker>>>) -> axum::Json<Value> {
    let docker = docker.lock().expect("container API state");
    let exited = docker
        .created
        .as_ref()
        .zip(docker.name.as_ref())
        .filter(|_| docker.starts > 0 && !docker.running);
    axum::Json(json!(exited.map_or_else(Vec::new, |(created, name)| vec![
        json!({
            "Id": CONTAINER_ID,
            "Names": [format!("/{name}")],
            "State": "exited",
            "Labels": created["Labels"],
        })
    ])))
}

/// Remove the worker's container unless it runs.
async fn remove_container(State(docker): State<Arc<Mutex<FakeDocker>>>) -> StatusCode {
    let mut docker = docker.lock().expect("container API state");
    let running = docker.running;
    let removed = docker.created.take_if(|_| !running).is_some();
    [
        StatusCode::NOT_FOUND,
        StatusCode::NO_CONTENT,
        StatusCode::CONFLICT,
    ][usize::from(removed) + 2 * usize::from(running)]
}

async fn start_container(State(docker): State<Arc<Mutex<FakeDocker>>>) -> StatusCode {
    let gate: Arc<tokio::sync::Semaphore> = {
        let mut docker = docker.lock().expect("container API state");
        docker.starts += 1;
        docker.running = docker.created.is_some();
        docker.start_gate.clone()
    };
    drop(gate.acquire().await.expect("start gate"));
    take(&mut docker.lock().expect("container API state").start, 204)
}

async fn kill_container(State(docker): State<Arc<Mutex<FakeDocker>>>) -> StatusCode {
    docker.lock().expect("container API state").running = false;
    StatusCode::NO_CONTENT
}

async fn inspect_container(State(docker): State<Arc<Mutex<FakeDocker>>>) -> Response {
    let gate: Arc<tokio::sync::Semaphore> = {
        let mut docker = docker.lock().expect("container API state");
        docker.inspects += 1;
        docker.inspect_gate.clone()
    };
    gate.acquire().await.expect("inspect gate").forget();
    let docker = docker.lock().expect("container API state");
    let running = docker.running;
    let status: &str =
        ["created", "exited", "running"][usize::from(docker.starts > 0) + usize::from(running)];
    let started_at: &str =
        ["0001-01-01T00:00:00Z", "2026-01-01T00:00:00Z"][usize::from(docker.starts > 0)];
    docker
        .created
        .clone()
        .filter(|_| !docker.inspect_down)
        .map_or_else(
            || {
                [StatusCode::NOT_FOUND, StatusCode::SERVICE_UNAVAILABLE]
                    [usize::from(docker.inspect_down)]
                .into_response()
            },
            |created| {
                axum::Json(json!({
                    "Config": {"Labels": created["Labels"]},
                    "Image": created["Image"],
                    "State": {
                        "Running": running, "Status": status, "ExitCode": 0,
                        "StartedAt": started_at,
                    },
                }))
                .into_response()
            },
        )
}

/// The next status `answers` holds for a request, or `otherwise` once it runs out.
fn take(answers: &mut std::collections::VecDeque<u16>, otherwise: u16) -> StatusCode {
    StatusCode::from_u16(answers.pop_front().unwrap_or(otherwise)).expect("status")
}
