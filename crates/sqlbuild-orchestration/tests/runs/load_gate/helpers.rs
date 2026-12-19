//! A production-sized job group run on a PostgreSQL control store reached over a network with round-trip latency, while simulated workers report and people watch.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use chrono::{TimeDelta, Utc};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

use crate::api::constants::PASSWORD_CSRF_HEADER;
use crate::api::models::{ApiAuthentication, HumanLogin, ServerFacts};
use crate::api::tests::helpers::start_api_with_facts;
use crate::credentials::main::tokens::issue_token::issue_token;
use crate::credentials::models::{AuditContext, CredentialScope};
use crate::credentials::tests::role_helpers::role_fixture;
use crate::health::models::ServerHealth;
use crate::releases::constants::TEST_RELEASE;
use crate::run_output::models::{OutputBatch, OutputStream};
use crate::run_output::tests::helpers::{output_store, segment};
use crate::runs::main::execution::change_run::change_run;
use crate::runs::main::execution::observe_run::observe_run;
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::models::{
    JobRunRequest, NodeOutcome, RetryMemberRequest, RetryMemberScope, RunAuthority, RunChange,
    RunChangeRequest, RunClaim, RunOutcome, RunReasonCode, RunStatus,
};
use crate::runs::tests::group_finish_helpers::node_finished;
use crate::runs::tests::helpers::{rows, snapshot};
use crate::runs::tests::load_gate_test_types::{
    LoadGateObserved, LoadLauncher, LoadScenario, LoadTally, LoadWorkers, LocationSynced,
    PlansAnswered,
};
use crate::runs::tests::location_sync_helpers::{
    build_history, location_client, sync_after, sync_history,
};
use crate::runs::tests::plans_helpers::plan_while_running;
use crate::scheduler::main::run_scheduler::run_scheduler;
use crate::scheduler::models::{SchedulerLease, SchedulerState};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::models::SnapshotInput;
use crate::store::errors::ControlError;
use crate::store::main::{migrate_store::migrate_store, open_server_store::open_server_store};
use crate::store::models::{ControlPool, ControlStore, Parameter};
use crate::store::tests::store_helpers::{close_test_store, open_test_store};
use crate::store::tests::store_test_types::Backend;
use crate::worker::errors::WorkerError;
use crate::worker::main::{
    connect_worker::connect_worker, open_outbox::open_outbox, start_worker::start_worker,
};

/// Set in the child process that runs the scenario alone, so no other test shares its machine or its counts.
const CHILD_VARIABLE: &str = "SQLBUILD_TEST_LOAD_GATE_CHILD";
/// Marks the child's measurement on its standard output.
const MEASUREMENT_MARKER: &str = "load-gate-measurement: ";
/// The group's job key.
const LOAD_GROUP: &str = "nightly_load_group";
/// How many nodes a simulated worker runs between output batches.
const OUTPUT_EVERY: usize = 10;
/// How often the poller asks `/api/health`.
const HEALTH_POLL: Duration = Duration::from_millis(200);
/// The host people reach the server at, signing in with a password.
const PERSON_HOST: &str = "control.example.com";
/// How often a person's open runs page lists the location's runs.
const RUN_LIST_POLL: Duration = Duration::from_secs(1);
/// How often the scenario reads whether the group has ended.
const GROUP_POLL: Duration = Duration::from_millis(100);
/// How long the group may take before the scenario stops waiting for it.
const GROUP_DEADLINE: Duration = Duration::from_secs(2_700);
/// How long the API may take to stop once its requests have drained.
const API_STOP: Duration = Duration::from_secs(60);
/// How far apart the person's plans are.
const PLAN_EVERY: Duration = Duration::from_secs(10);
/// The bytes one direction of a proxied connection reads at once.
const PROXY_CHUNK: usize = 64 * 1024;

/// `scenario` measured in a child process running only `test`, a test's full path; `None` without PostgreSQL.
pub(crate) fn measured_in_own_process(
    test: &str,
    scenario: LoadScenario,
) -> Option<LoadGateObserved> {
    let None = std::env::var_os(CHILD_VARIABLE) else {
        return measured_here(scenario);
    };
    std::env::var_os("SQLBUILD_TEST_CONTROL_POSTGRES_URL")?;
    // One scenario at a time, so two tests' scenarios never share the machine or the PostgreSQL server.
    static ALONE: Mutex<()> = Mutex::new(());
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let name = test.split_once("::").map_or(test, |(_, path)| path);
    let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args([name, "--exact", "--nocapture", "--test-threads", "1"])
        .env(CHILD_VARIABLE, "1")
        .output()
        .expect("run the scenario alone");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "the scenario failed: {stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let line = stdout
        .lines()
        .find_map(|line| {
            line.split_once(MEASUREMENT_MARKER)
                .map(|(_, measured)| measured)
        })
        .expect("the child reports its measurement");
    Some(serde_json::from_str(line).expect("measurement"))
}

/// The scenario run in this process on a runtime with threads of its own, as a server has, also written to standard output for the parent.
fn measured_here(scenario: LoadScenario) -> Option<LoadGateObserved> {
    let measured = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .expect("server runtime")
        .block_on(group_under_load(scenario))?;
    println!(
        "{MEASUREMENT_MARKER}{}",
        serde_json::to_string(&measured).expect("measurement JSON")
    );
    Some(measured)
}

/// Run the group on a server whose control database is behind the latency proxy, with the scheduler and simulated workers it launches, while `/api/health` is polled; then read how it ended.
async fn group_under_load(scenario: LoadScenario) -> Option<LoadGateObserved> {
    let fixture = open_test_store(Backend::Postgres).await?;
    migrate_store(&fixture.store).await.expect("migrate");
    let store = proxied_store(&fixture.address, scenario).await;
    let roles = role_fixture(&store).await;
    let (input, job_nodes) = load_snapshot(roles.location_id, scenario);
    publish_snapshot(&store, &input).await.expect("publish");
    let output = tempfile::tempdir().expect("output folder");
    let health = ServerHealth::new(TEST_RELEASE, true);
    let api = start_api_with_facts(
        &store,
        ApiAuthentication {
            login: HumanLogin::Password(format!("https://{PERSON_HOST}")),
            ..ApiAuthentication::default()
        },
        ServerFacts {
            scheduler: true,
            output: Some(output_store(&store, output.path(), None)),
            health: health.clone(),
            ..ServerFacts::default()
        },
    )
    .await;
    let generation = input.generation;
    let nodes: Vec<String> = job_nodes.values().flatten().cloned().collect();
    let location = location_client(&store, (&api.url, &roles.context), roles.location_id).await;
    // The location mirrors its state table before the group starts; it restarts later, when some builds are gone and some new.
    let syncing = async {
        let after = scenario.restart_after_ms?;
        let builds = scenario.history_builds;
        sync_history(
            &location,
            generation,
            &build_history(&nodes, builds, (0, 0)),
        )
        .await
        .expect("mirror the location's history before the group starts");
        Some(tokio::spawn(sync_after(
            location.clone(),
            (generation, build_history(&nodes, builds, (2, 1))),
            Duration::from_millis(after),
        )))
    }
    .await;
    let workers = LoadWorkers {
        api_url: api.url.clone(),
        baseline: Arc::new(input),
        job_nodes: Arc::new(job_nodes),
        scenario,
        active: Arc::new(Mutex::new(BTreeSet::new())),
        tally: Arc::new(Mutex::new(LoadTally::default())),
    };
    let group = Uuid::now_v7();
    let requested = Instant::now();
    request_job_run(
        &store,
        (&roles.context, None),
        &group_request(group, roles.location_id),
    )
    .await
    .expect("request the group run");
    let cancelling = scenario.cancel_after_ms.map(|after| {
        tokio::spawn(cancel_group(
            store.clone(),
            (group, roles.context.clone()),
            Duration::from_millis(after),
        ))
    });
    let retrying = scenario.failed_member.map(|member| {
        tokio::spawn(retry_failed_member(
            store.clone(),
            (
                format!("{}/api/control/runs/retry-member", api.url),
                format!("Session {}", roles.administrator.bearer),
            ),
            group,
            format!("job_{member:02}"),
        ))
    });
    // A person plans a command on a node of every fourth member, 10 s apart, answered by a location session of its own.
    let planning = (scenario.plans > 0).then(|| {
        let commands: Vec<Vec<String>> = nodes
            .iter()
            .step_by(nodes.len() / scenario.plans)
            .take(scenario.plans)
            .map(|node| vec!["build".to_owned(), node.clone()])
            .collect();
        tokio::spawn(plan_while_running(
            (store.clone(), location.clone()),
            (
                roles.context.clone(),
                roles.administrator.identity.principal_id,
                roles.location_id,
            ),
            (commands, PLAN_EVERY),
        ))
    });
    let stop = Arc::new(AtomicBool::new(false));
    let poller = tokio::spawn(poll_health(format!("{}/api/health", api.url), stop.clone()));
    let lister = tokio::spawn(poll_run_lists(
        format!(
            "{}/api/control/locations/{}/targets/development/runs?limit=100",
            api.url, roles.location_id
        ),
        format!("Session {}", roles.administrator.bearer),
        stop.clone(),
    ));
    let (shutdown, stopping) = watch::channel(false);
    let launcher = LoadLauncher {
        location: roles.location_id,
        context: roles.context.clone(),
        workers: workers.clone(),
    };
    let scheduling = {
        let (store, state) = (
            store.clone(),
            SchedulerState::new(health.server_id()).with_health(health.clone()),
        );
        tokio::spawn(async move { run_scheduler(&store, state, stopping, launcher).await })
    };
    let (group_status, ended) = group_end(&store, (group, &workers.tally), &scheduling).await;
    let cancelled: Option<(Instant, u64, u64)> =
        async { Some(cancelling?.await.expect("join the cancel")) }.await;
    // A group that ended or gave up before its member failed never gets the retry, so the person stops waiting for the failure then.
    let retry_answer: Option<(u16, u64)> = async {
        let retrying = retrying?;
        retrying.abort();
        retrying.await.map_or_else(
            |error| {
                assert!(error.is_cancelled(), "join the retry: {error}");
                None
            },
            Some,
        )
    }
    .await;
    // Plans still unanswered once the group ended are a failure, not a wait.
    let planned: Option<Result<PlansAnswered, String>> = async {
        let planning = planning?;
        planning.abort();
        Some(planning.await.unwrap_or_else(|error| {
            assert!(error.is_cancelled(), "join the plans: {error}");
            Err("the person's plans weren't all answered before the group ended".into())
        }))
    }
    .await;
    let synced: Option<Result<LocationSynced, String>> =
        async { Some(syncing?.await.expect("join the location sync")) }.await;
    workers
        .tally
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .failures
        .extend(
            synced
                .clone()
                .and_then(Result::err)
                .into_iter()
                .chain(planned.clone().and_then(Result::err)),
        );
    stop.store(true, Ordering::SeqCst);
    let (slowest_health_ms, health_answers, control_database_failures) =
        poller.await.expect("health poller");
    let (slowest_run_list_ms, run_list_answers, run_list_failures) =
        lister.await.expect("run list poller");
    // A scheduler that already stopped on an error has dropped its end; its join reports why.
    let _ = shutdown.send(true);
    scheduling
        .await
        .expect("join the scheduler")
        .expect("the scheduler stopped cleanly");
    workers
        .tally
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .failures
        .extend(health_failures(&health));
    let observed = observed(&store, (group, roles.location_id), &workers.tally).await;
    // Requests still queued behind the writer finish first, so the server takes longer to stop than an idle one.
    api.shutdown.send(()).expect("request API shutdown");
    tokio::time::timeout(API_STOP, api.task)
        .await
        .expect("the API stops")
        .expect("join the API server")
        .expect("the API server stopped cleanly");
    close_test_store(fixture).await;
    Some(LoadGateObserved {
        group_status,
        control_database_failures,
        slowest_health_ms,
        health_answers,
        slowest_run_list_ms,
        run_list_answers,
        run_list_failures,
        finalised_ms: observed.1.map_or(u64::MAX, |last| {
            millis(ended.saturating_duration_since(last))
        }),
        wall_ms: millis(ended - requested),
        running_at_cancel: cancelled.map_or(0, |(_, running, _)| running),
        queued_at_cancel: cancelled.map_or(0, |(_, _, queued)| queued),
        cancel_settled_ms: cancelled.map_or(0, |(asked, _, _)| {
            millis(ended.saturating_duration_since(asked))
        }),
        location_sync: synced.and_then(Result::ok),
        retried: retry_answer.is_some_and(|(status, _)| status == 200),
        retry_answer,
        plans: planned.and_then(Result::ok),
        ..observed.0
    })
}

/// The store a server sized for the scenario's workers opens through a latency proxy in front of `address`'s PostgreSQL server.
async fn proxied_store(address: &str, scenario: LoadScenario) -> ControlStore {
    let mut url = reqwest::Url::parse(address).expect("test PostgreSQL URL");
    let upstream = format!(
        "{}:{}",
        url.host_str().expect("PostgreSQL host"),
        url.port().unwrap_or(5432)
    );
    let proxy = latency_proxy(upstream, Duration::from_micros(scenario.latency_us)).await;
    url.set_host(Some("127.0.0.1")).expect("proxy host");
    url.set_port(Some(proxy.port())).expect("proxy port");
    open_server_store(
        url.as_str(),
        ControlPool::for_server(None, scenario.workers),
    )
    .await
    .expect("open the store through the proxy")
}

/// The scenario's project and each member job's nodes: `members` jobs `job_00`, `job_01`, ..., in one group, where `job_i` waits for `job_{i - layer_width}` and each of its nodes reads the node at the same place in that job.
fn load_snapshot(
    location: Uuid,
    scenario: LoadScenario,
) -> (SnapshotInput, BTreeMap<String, Vec<String>>) {
    let mut input = snapshot(location);
    // The role fixture published the location's first generation.
    input.generation = 2;
    let model = input.nodes["customers"].clone();
    let per_member = scenario.nodes / scenario.members;
    let job_nodes: BTreeMap<String, Vec<String>> = (0..scenario.members)
        .map(|member| {
            let nodes = (0..per_member)
                .map(|index| format!("load_{member:02}_{index:04}"))
                .collect();
            (format!("job_{member:02}"), nodes)
        })
        .collect();
    let mut jobs = serde_json::Map::new();
    let mut waits = serde_json::Map::new();
    for (member, (job, nodes)) in job_nodes.iter().enumerate() {
        let upstream = member.checked_sub(scenario.layer_width);
        for (index, key) in nodes.iter().enumerate() {
            let mut node = model.clone();
            node.definition["deps"] = json!(
                upstream
                    .map(|upstream| vec![format!("load_{upstream:02}_{index:04}")])
                    .unwrap_or_default()
            );
            input.nodes.insert(key.clone(), node);
        }
        jobs.insert(
            job.clone(),
            json!({"description": format!("Build slice {member}"), "selection": nodes}),
        );
        waits.insert(
            job.clone(),
            json!(
                upstream
                    .map(|upstream| vec![format!("job_{upstream:02}")])
                    .unwrap_or_default()
            ),
        );
    }
    let selection: Vec<&String> = job_nodes.values().flatten().collect();
    input.documents.insert("jobs".into(), Value::Object(jobs));
    input.documents.insert(
        "groups".into(),
        json!({LOAD_GROUP: {
            "description": "Every slice, layer by layer",
            "selection": selection,
            "jobs": waits,
        }}),
    );
    (input, job_nodes)
}

/// A person's request to run the group now.
fn group_request(group: Uuid, location: Uuid) -> JobRunRequest {
    JobRunRequest {
        run_id: group,
        location_id: location,
        target: "development".into(),
        job_key: LOAD_GROUP.into(),
        reason: "Run every slice under production load".into(),
        priority: 0,
        window: None,
        full_refresh: false,
        select: Vec::new(),
        exclude: Vec::new(),
    }
}

/// After `after`, a person cancels the group: when they asked, and how many of its members were then launched or running, and still queued.
async fn cancel_group(
    store: ControlStore,
    (group, context): (Uuid, AuditContext),
    after: Duration,
) -> (Instant, u64, u64) {
    tokio::time::sleep(after).await;
    let members = rows(
        &store,
        "SELECT COUNT(*) FILTER (WHERE status IN ('launched', 'running')) AS running, \
         COUNT(*) FILTER (WHERE status='queued') AS queued FROM sqb_runs WHERE parent_run_id=$1",
        vec![Parameter::Id(group)],
    )
    .await;
    let count = |column: &str| {
        members
            .first()
            .and_then(|row| row[column].as_i64())
            .and_then(|count| u64::try_from(count).ok())
            .unwrap_or_default()
    };
    let asked = Instant::now();
    change_run(
        &store,
        RunAuthority::Operator(&context),
        &RunChangeRequest {
            event_id: Uuid::now_v7(),
            run_id: group,
            claim_id: None,
            change: RunChange::CancelRequested {
                actor: context.actor.clone(),
                reason: "Stop the load group midway".into(),
            },
        },
    )
    .await
    .expect("cancel the group while it runs");
    (asked, count("running"), count("queued"))
}

/// Once the first attempt of `job_key` has failed, a person retries its unfinished nodes inside the still-running group through the server's API, as the web UI asks: the answer's HTTP status and how long it took.
async fn retry_failed_member(
    store: ControlStore,
    (url, authorization): (String, String),
    group: Uuid,
    job_key: String,
) -> (u16, u64) {
    for _ in 0_u64.. {
        let failed = rows(
            &store,
            "SELECT COUNT(*) AS count FROM sqb_runs WHERE parent_run_id=$1 AND job_key=$2 AND status='failed'",
            vec![Parameter::Id(group), Parameter::Text(job_key.clone())],
        )
        .await;
        let true = failed
            .first()
            .and_then(|row| row["count"].as_i64())
            .is_some_and(|count| count > 0)
        else {
            tokio::time::sleep(Duration::from_millis(250)).await;
            continue;
        };
        break;
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .expect("HTTP client");
    let request = RetryMemberRequest {
        run_id: Uuid::now_v7(),
        job_group_run_id: group,
        job_key,
        scope: RetryMemberScope::UnfinishedNodes,
        reason: "Retried from the web UI".into(),
    };
    let asked = Instant::now();
    let status: u16 = client
        .post(&url)
        .header(reqwest::header::HOST, PERSON_HOST)
        .header(reqwest::header::ORIGIN, format!("https://{PERSON_HOST}"))
        .header(reqwest::header::AUTHORIZATION, &authorization)
        .header(PASSWORD_CSRF_HEADER, "load-gate")
        .json(&request)
        .send()
        .await
        .map_or(0, |response| response.status().as_u16());
    (status, millis(asked.elapsed()))
}

/// Record that the scheduler launched `claim`, issue its worker a run-scoped token as `context`, and start a simulated worker for it on a thread of its own, as a worker process runs apart from the server.
pub(crate) async fn launch(
    (store, lease): (&ControlStore, &SchedulerLease),
    context: &AuditContext,
    claim: RunClaim,
    workers: &LoadWorkers,
) -> Result<(), ControlError> {
    let (run_id, claim_id) = (claim.request.run_id, claim.claim_id);
    change_run(
        store,
        RunAuthority::Scheduler(lease),
        &RunChangeRequest {
            event_id: Uuid::now_v7(),
            run_id,
            claim_id: Some(claim_id),
            change: RunChange::Launched { container_id: None },
        },
    )
    .await?;
    let token = issue_token(
        store,
        context,
        CredentialScope::Run { run_id, claim_id },
        Utc::now() + TimeDelta::hours(2),
    )
    .await?;
    let job_nodes: Vec<String> = claim
        .request
        .job_key
        .as_ref()
        .and_then(|job| workers.job_nodes.get(job))
        .cloned()
        .unwrap_or_default();
    // A person's retry builds only what its selection names; the failing member's first attempt fails halfway.
    let retried = claim.request.member_attempt.is_some();
    let fails = !retried
        && workers
            .scenario
            .failed_member
            .map(|member| format!("job_{member:02}"))
            == claim.request.job_key;
    let fail_at = fails.then_some(job_nodes.len() / 2);
    let retry_nodes: Option<Vec<String>> =
        retried.then(|| claim.request.selection.iter().cloned().collect());
    let nodes = retry_nodes.unwrap_or(job_nodes);
    let workers = workers.clone();
    workers.active().insert(run_id);
    std::thread::spawn(move || {
        let worked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("worker runtime")
                .block_on(work(
                    &workers,
                    (&token.bearer, (run_id, claim_id)),
                    (&nodes, fail_at),
                ))
        }))
        .unwrap_or_else(|_| Err("the simulated worker panicked".into()));
        let mut tally = workers.tally.lock().unwrap_or_else(PoisonError::into_inner);
        tally.unreported.extend(
            worked
                .as_ref()
                .is_ok_and(|started| !started)
                .then_some((run_id, claim_id)),
        );
        tally.last_member_ended = worked
            .is_ok()
            .then(Instant::now)
            .or(tally.last_member_ended);
        tally.failures.extend(
            worked
                .err()
                .map(|failure| format!("worker for run {run_id}: {failure}")),
        );
        drop(tally);
        workers.active().remove(&run_id);
    });
    Ok(())
}

/// A simulated worker: verify and start the run, keep its heartbeat going, run each node for the scenario's node time, and end the run as succeeded, failed at node `fail_at`, or cancelled before its next node once a heartbeat brings a cancel, reporting as the build's worker does: each node's start waits until the server has it, its end and the run's end go through the outbox, which the worker drains before it exits, and its output goes in batches. False when the run was cancelled before the worker started it, so it reported no end.
async fn work(
    workers: &LoadWorkers,
    (bearer, (run_id, claim_id)): (&str, (Uuid, Uuid)),
    (nodes, fail_at): (&[String], Option<usize>),
) -> Result<bool, String> {
    let client = connect_worker(&workers.api_url, bearer, (run_id, claim_id))
        .map_err(|error| error.to_string())?;
    let started = start_worker(&client, &workers.baseline).await;
    let false = matches!(started, Err(WorkerError::Cancelled)) else {
        return Ok(false);
    };
    let session = started.map_err(|error| error.to_string())?;
    let outbox = open_outbox(&client, (session.grace, session.control_lost()))
        .map_err(|error| error.to_string())?;
    let change = |change: RunChange| RunChangeRequest {
        event_id: Uuid::now_v7(),
        run_id,
        claim_id: Some(claim_id),
        change,
    };
    let (mut stopped, mut failed) = (false, false);
    for (index, node) in nodes.iter().enumerate() {
        stopped = session.cancel_requested();
        let false = stopped else {
            break;
        };
        outbox
            .confirm(change(RunChange::NodeStarted {
                node_key: node.clone(),
            }))
            .map_err(|error| error.to_string())?;
        tokio::time::sleep(Duration::from_millis(workers.scenario.node_work_ms)).await;
        failed = fail_at == Some(index);
        let failure = failed.then_some(NodeOutcome::Failed);
        let outcome = failure.unwrap_or(NodeOutcome::Success);
        outbox
            .push(change(node_finished(
                node,
                (outcome, Some(1)),
                (None, failed.then_some("the slice's query failed"), None),
                None,
            )))
            .map_err(|error| error.to_string())?;
        let false = failed else {
            break;
        };
        let batch = (index + 1) / OUTPUT_EVERY;
        let true = (index + 1) % OUTPUT_EVERY == 0 else {
            continue;
        };
        client
            .publish_output_batch(&OutputBatch {
                batch: batch as u64,
                segments: vec![segment(
                    Some(&format!("model:{node}")),
                    OutputStream::Stdout,
                    &format!("built {OUTPUT_EVERY} slices up to {node}\n"),
                )],
            })
            .await
            .map_err(|error| error.to_string())?;
    }
    let ended_failed = failed.then(|| RunChange::Finished {
        outcome: RunOutcome::Failed,
        reason: "a slice failed".into(),
        reason_code: None,
        exit_code: Some(1),
        help: None,
    });
    let cancelled = stopped.then(|| RunChange::Finished {
        outcome: RunOutcome::Cancelled,
        reason: "cancelled before its next slice".into(),
        reason_code: Some(RunReasonCode::Cancelled),
        exit_code: Some(1),
        help: None,
    });
    let finished = ended_failed
        .or(cancelled)
        .unwrap_or_else(|| RunChange::Finished {
            outcome: RunOutcome::Success,
            reason: "every slice built".into(),
            reason_code: None,
            exit_code: Some(0),
            help: None,
        });
    outbox
        .push(change(finished))
        .map_err(|error| error.to_string())?;
    outbox.drain().map_err(|error| error.to_string())?;
    outbox.close();
    drop(session);
    Ok(true)
}

/// Ask `url` every `HEALTH_POLL` until `stop` is set: the slowest answer in milliseconds, how many answers came, and how many said the control database wasn't healthy.
async fn poll_health(url: String, stop: Arc<AtomicBool>) -> (u64, u64, u64) {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .expect("HTTP client");
    let (mut slowest, mut answers, mut failing) = (0, 0, 0);
    for _ in 0_u64.. {
        let false = stop.load(Ordering::SeqCst) else {
            break;
        };
        let asked = Instant::now();
        let report: Option<Value> =
            async { client.get(&url).send().await.ok()?.json().await.ok() }.await;
        slowest = slowest.max(millis(asked.elapsed()));
        answers += u64::from(report.is_some());
        failing += u64::from(report.is_none_or(|report| {
            report["components"].as_array().is_some_and(|components| {
                components.iter().any(|component| {
                    component["component"] == "control_database" && component["status"] != "healthy"
                })
            })
        }));
        tokio::time::sleep(HEALTH_POLL).await;
    }
    (slowest, answers, failing)
}

/// List the location's newest runs as a signed-in person's open runs page does, every `RUN_LIST_POLL` until `stop`: the slowest answer in milliseconds, the answers that listed runs, and the requests that failed or were refused.
async fn poll_run_lists(
    url: String,
    authorization: String,
    stop: Arc<AtomicBool>,
) -> (u64, u64, u64) {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .expect("HTTP client");
    let (mut slowest, mut answers, mut failures) = (0, 0, 0);
    for _ in 0_u64.. {
        let false = stop.load(Ordering::SeqCst) else {
            break;
        };
        let asked = Instant::now();
        let listing: Option<Value> = async {
            client
                .get(&url)
                .header(reqwest::header::HOST, PERSON_HOST)
                .header(reqwest::header::AUTHORIZATION, &authorization)
                .send()
                .await
                .ok()?
                .error_for_status()
                .ok()?
                .json()
                .await
                .ok()
        }
        .await;
        slowest = slowest.max(millis(asked.elapsed()));
        let listed = listing.is_some_and(|listing| listing["runs"].is_array());
        answers += u64::from(listed);
        failures += u64::from(!listed);
        tokio::time::sleep(RUN_LIST_POLL).await;
    }
    (slowest, answers, failures)
}

/// Wait for the group run to end: its status, and when it was first seen ended; its last status and now when it doesn't end by `GROUP_DEADLINE`, or once a worker has failed or `scheduling` has stopped, since the assertions fail then anyway.
async fn group_end<T>(
    store: &ControlStore,
    (group, tally): (Uuid, &Mutex<LoadTally>),
    scheduling: &tokio::task::JoinHandle<T>,
) -> (String, Instant) {
    let polls = GROUP_DEADLINE.as_millis() / GROUP_POLL.as_millis();
    for _ in 0..polls {
        let status = observe_run(store, group)
            .await
            .expect("observe the group run")
            .status;
        let failed = !tally
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .failures
            .is_empty();
        let false = (status.is_terminal() || failed || scheduling.is_finished()) else {
            return (status_name(status), Instant::now());
        };
        tokio::time::sleep(GROUP_POLL).await;
    }
    let status = observe_run(store, group)
        .await
        .expect("observe the group run")
        .status;
    (status_name(status), Instant::now())
}

/// What the server's health recorded failing at any point: the control database, which a request's store failure marks and a later probe clears, and the scheduler.
fn health_failures(health: &ServerHealth) -> Vec<String> {
    let state = health.state();
    [
        (
            "control database",
            state.control_database.last_failure.as_ref(),
        ),
        (
            "scheduler",
            state
                .scheduler
                .as_ref()
                .and_then(|scheduler| scheduler.last_failure.as_ref()),
        ),
    ]
    .into_iter()
    .filter_map(|(component, failure)| {
        failure.map(|failure| format!("{component} failed: {}", failure.reason))
    })
    .collect()
}

/// `status` as the API spells it.
fn status_name(status: RunStatus) -> String {
    let status = serde_json::to_value(status).expect("run status");
    status.as_str().unwrap_or_default().to_owned()
}

/// How the group's members and nodes ended, the location's runs still open, and what the scheduler and workers tallied; with when the last member ended.
async fn observed(
    store: &ControlStore,
    (group, location): (Uuid, Uuid),
    tally: &Mutex<LoadTally>,
) -> (LoadGateObserved, Option<Instant>) {
    let count = |rows: Vec<Value>| {
        rows.first()
            .and_then(|row| row["count"].as_i64())
            .unwrap_or(-1)
    };
    let members_succeeded = count(
        rows(
            store,
            "SELECT COUNT(*) AS count FROM sqb_runs WHERE parent_run_id=$1 AND status='success'",
            vec![Parameter::Id(group)],
        )
        .await,
    );
    let nodes_succeeded = count(
        rows(
            store,
            "SELECT COUNT(*) AS count FROM sqb_run_nodes n JOIN sqb_runs r ON r.run_id=n.run_id \
             WHERE r.parent_run_id=$1 AND n.kind='node' AND n.status='success'",
            vec![Parameter::Id(group)],
        )
        .await,
    );
    let members_cancelled = count(
        rows(
            store,
            "SELECT COUNT(*) AS count FROM sqb_runs WHERE parent_run_id=$1 AND status='cancelled'",
            vec![Parameter::Id(group)],
        )
        .await,
    );
    let members_stopped_running = count(
        rows(
            store,
            "SELECT COUNT(*) AS count FROM sqb_runs WHERE parent_run_id=$1 AND status='cancelled' \
             AND started_at IS NOT NULL",
            vec![Parameter::Id(group)],
        )
        .await,
    );
    let nodes_unfinished = count(
        rows(
            store,
            "SELECT COUNT(*) AS count FROM sqb_run_nodes n JOIN sqb_runs r ON r.run_id=n.run_id \
             WHERE r.parent_run_id=$1 AND n.kind='node' AND n.status IN ('pending', 'running')",
            vec![Parameter::Id(group)],
        )
        .await,
    );
    let left_open = count(
        rows(
            store,
            "SELECT COUNT(*) AS count FROM sqb_runs WHERE location_id=$1 \
             AND status IN ('queued', 'launched', 'running', 'unresponsive')",
            vec![Parameter::Id(location)],
        )
        .await,
    );
    let members_failed = count(
        rows(
            store,
            "SELECT COUNT(*) AS count FROM sqb_runs WHERE parent_run_id=$1 AND status='failed'",
            vec![Parameter::Id(group)],
        )
        .await,
    );
    // Members other than the retry that started between the person asking for it and its end: the rest of the group kept going meanwhile.
    let started_during_retry = count(
        rows(
            store,
            "SELECT COUNT(DISTINCT m.run_id) AS count FROM sqb_runs m JOIN sqb_runs r ON r.parent_run_id=m.parent_run_id \
             AND r.rerun_of_run_id IS NOT NULL WHERE m.parent_run_id=$1 AND m.rerun_of_run_id IS NULL \
             AND m.started_at > r.queued_at AND m.started_at < r.ended_at",
            vec![Parameter::Id(group)],
        )
        .await,
    );
    // Nodes of members other than the retried one that started between the person asking for the retry and its end: the rest of the group advanced meanwhile.
    let other_nodes_started_during_retry = count(
        rows(
            store,
            "SELECT COUNT(*) AS count FROM sqb_run_nodes n JOIN sqb_runs m ON m.run_id=n.run_id \
             JOIN sqb_runs r ON r.parent_run_id=m.parent_run_id AND r.rerun_of_run_id IS NOT NULL \
             WHERE m.parent_run_id=$1 AND m.job_key<>r.job_key AND n.kind='node' \
             AND n.started_at > r.queued_at AND n.started_at < r.ended_at",
            vec![Parameter::Id(group)],
        )
        .await,
    );
    let mirrored_builds = count(
        rows(
            store,
            "SELECT COUNT(*) AS count FROM sqb_warehouse_fingerprints WHERE location_id=$1 AND target='development'",
            vec![Parameter::Id(location)],
        )
        .await,
    );
    let tally = tally.lock().unwrap_or_else(PoisonError::into_inner);
    (
        LoadGateObserved {
            mirrored_builds: u64::try_from(mirrored_builds).unwrap_or_default(),
            members_failed: u64::try_from(members_failed).unwrap_or_default(),
            started_during_retry: u64::try_from(started_during_retry).unwrap_or_default(),
            other_nodes_started_during_retry: u64::try_from(other_nodes_started_during_retry)
                .unwrap_or_default(),
            members_succeeded: u64::try_from(members_succeeded).unwrap_or_default(),
            nodes_succeeded: u64::try_from(nodes_succeeded).unwrap_or_default(),
            left_open: u64::try_from(left_open).unwrap_or(u64::MAX),
            members_cancelled: u64::try_from(members_cancelled).unwrap_or_default(),
            members_stopped_running: u64::try_from(members_stopped_running).unwrap_or_default(),
            nodes_unfinished: u64::try_from(nodes_unfinished).unwrap_or(u64::MAX),
            fences: tally.fences,
            pool_timeouts: tally.pool_timeouts,
            unresponsive: tally.unresponsive,
            failures: tally.failures.clone(),
            ..LoadGateObserved::default()
        },
        tally.last_member_ended,
    )
}

/// `duration` in whole milliseconds.
fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// A local TCP proxy to `upstream` (`host:port`) that delivers each direction's bytes `delay` after they were sent, as a network with that one-way latency does, without limiting throughput; it serves until the test's runtime stops.
pub(crate) async fn latency_proxy(upstream: String, delay: Duration) -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind the latency proxy");
    let address = listener.local_addr().expect("latency proxy address");
    tokio::spawn(async move {
        for _ in 0_u64.. {
            let Ok((client, _)) = listener.accept().await else {
                return;
            };
            let upstream = upstream.clone();
            tokio::spawn(async move {
                let Ok(server) = TcpStream::connect(&upstream).await else {
                    return;
                };
                let _ = client.set_nodelay(true);
                let _ = server.set_nodelay(true);
                let (client_read, client_write) = client.into_split();
                let (server_read, server_write) = server.into_split();
                tokio::join!(
                    delayed(client_read, server_write, delay),
                    delayed(server_read, client_write, delay),
                );
            });
        }
    });
    address
}

/// Copy `from` to `to`, each chunk `delay` after it was read, until either side closes.
async fn delayed(
    mut from: tokio::net::tcp::OwnedReadHalf,
    mut to: tokio::net::tcp::OwnedWriteHalf,
    delay: Duration,
) {
    let (sent, mut arriving) = mpsc::unbounded_channel::<(Instant, Vec<u8>)>();
    let reading = async move {
        let mut buffer = vec![0_u8; PROXY_CHUNK];
        for _ in 0_u64.. {
            let Ok(read @ 1..) = from.read(&mut buffer).await else {
                return;
            };
            let Ok(()) = sent.send((Instant::now() + delay, buffer[..read].to_vec())) else {
                return;
            };
        }
    };
    let writing = async move {
        for _ in 0_u64.. {
            let Some((due, bytes)) = arriving.recv().await else {
                break;
            };
            tokio::time::sleep_until(due.into()).await;
            let Ok(()) = to.write_all(&bytes).await else {
                return;
            };
        }
        let _ = to.shutdown().await;
    };
    tokio::join!(reading, writing);
}
