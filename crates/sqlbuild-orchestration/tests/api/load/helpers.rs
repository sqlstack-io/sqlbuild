//! A production-sized project on a networked PostgreSQL control store: every statement pays a round trip, as it does on a hosted database, while a location syncs its history and a large job group starts.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use chrono::Utc;
use serde_json::{Value, json};
use sqlbuild_recall::records::main::event_object_row::event_object_row;
use sqlbuild_recall::records::models::RowEnvelope;
use sqlbuild_recall::schema::main::table_spec::table_spec;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::watch;
use tokio::time::Instant;
use uuid::Uuid;

use crate::api::tests::helpers::{start_api_with_facts, stop_api};
use crate::run_output::tests::helpers::output_store;
use crate::api::tests::plans_helpers::plan_request;
use crate::api::tests::test_types::{
    GroupRunsOutcome, GroupRunsUnderLoad, HistorySyncUnderLoad, LoadLauncher, LoadLocation,
    LoadProblems, LoadProject,
};
use crate::credentials::main::tokens::issue_token::issue_token;
use crate::credentials::models::CredentialScope;
use crate::credentials::tests::role_helpers::{credentials, role_fixture};
use crate::platform::main::health::report_location_health::report_location_health;
use crate::platform::main::work::connect_location_work::connect_location_work;
use crate::platform::models::{LocationHealth, LocationHealthReport};
use crate::run_output::models::{
    OutputBatch, OutputSegment, OutputStream, RecallBatch, RecallRecord,
};
use crate::runs::main::execution::advance_groups::advance_groups;
use crate::runs::main::execution::change_run::change_run;
use crate::runs::main::execution::claim_next_run::claim_next_run;
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::main::requests::request_member_cancel::request_member_cancel;
use crate::runs::main::requests::request_member_retry::request_member_retry;
use crate::runs::main::requests::request_person_plan::request_person_plan;
use crate::runs::models::{
    CancelMemberRequest, JobRunRequest, NodeOutcome, RetryMemberRequest, RetryMemberScope,
    RunAuthority, RunChange, RunChangeRequest, RunClaim, RunOutcome,
};
use crate::runs::tests::helpers::{rows, snapshot};
use crate::runs::tests::retry_helpers::node_finished;
use crate::runs::tests::test_types::ExactKeyPlanner;
use crate::scheduler::main::run_scheduler::run_scheduler;
use crate::scheduler::models::{SchedulerLease, SchedulerState};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::scheduler::types::RunLauncher;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes;
use crate::snapshots::models::{SnapshotInput, SnapshotNode};
use crate::store::errors::ControlError;
use crate::store::main::migrate_store::migrate_store;
use crate::store::main::open_store::open_store;
use crate::store::models::{ControlStore, Parameter};
use crate::store::tests::store_helpers::{close_store, close_test_store, open_test_store};
use crate::store::tests::store_test_types::{Backend, TestStore};
use crate::warehouse_metadata::models::MetadataBatch;
use crate::warehouse_metadata::tests::helpers::history_record;
use crate::worker::main::connect_worker::connect_worker;
use crate::worker::main::start_worker::start_worker;

/// Set to run the control store load scenario; it takes minutes, so the ordinary suite leaves it out.
const LOAD_SCENARIO: &str = "SQLBUILD_TEST_CONTROL_STORE_LOAD";
/// The location's target.
const TARGET: &str = "development";
/// How long a simulated worker takes to build one model.
const NODE_TIME: Duration = Duration::from_millis(40);
/// The member whose first run fails its last model, so a person retries it.
const FAILING_MEMBER: &str = "member_061";
/// Statuses of a run that has not ended.
const ACTIVE: [&str; 4] = ["queued", "launched", "running", "unresponsive"];
/// `ACTIVE` as an SQL list.
const ACTIVE_SQL: &str = "('queued', 'launched', 'running', 'unresponsive')";
/// The production-sized job group.
pub(crate) const MEMBER_GROUP: &str = "nightly_members";
/// The group of many small jobs.
pub(crate) const JOB_GROUP: &str = "hourly_jobs";

/// A TCP proxy to `upstream` that holds each write from a client for `latency` before passing it on, so each statement pays a network round trip.
pub(crate) async fn latency_proxy(upstream: SocketAddr, latency: Duration) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("proxy port");
    let address = listener.local_addr().expect("proxy address");
    tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            let server = tokio::net::TcpStream::connect(upstream)
                .await
                .expect("PostgreSQL behind the proxy");
            let ((client_reads, client_writes), (server_reads, server_writes)) =
                (client.into_split(), server.into_split());
            tokio::spawn(delayed_copy(client_reads, server_writes, latency));
            tokio::spawn(delayed_copy(server_reads, client_writes, Duration::ZERO));
        }
    });
    address
}

/// Pass what `from` sends to `to`, each write `latency` late, until either side closes.
async fn delayed_copy(mut from: OwnedReadHalf, mut to: OwnedWriteHalf, latency: Duration) {
    let mut buffer = vec![0_u8; 64 * 1024];
    while let Ok(read @ 1..) = from.read(&mut buffer).await {
        tokio::time::sleep(latency).await;
        let Ok(()) = to.write_all(&buffer[..read]).await else {
            return;
        };
    }
}

/// A second handle on `fixture`'s PostgreSQL store that reaches it through a latency proxy.
pub(crate) async fn proxied_store(fixture: &TestStore, latency: Duration) -> ControlStore {
    let mut url = reqwest::Url::parse(&fixture.address).expect("store URL");
    let upstream = tokio::net::lookup_host((
        url.host_str().expect("store host").to_owned(),
        url.port().unwrap_or(5432),
    ))
    .await
    .expect("store host resolves")
    .next()
    .expect("store address");
    let proxy = latency_proxy(upstream, latency).await;
    url.set_port(Some(proxy.port())).expect("proxied port");
    open_store(url.as_str()).await.expect("open proxied store")
}

/// A project of `project.nodes` models: `project.members` jobs of `project.member_nodes` models each in one group, and `project.jobs` jobs of `project.job_nodes` models in another, each job after the one `project.lanes` before it in its group.
pub(crate) fn load_snapshot(location: Uuid, project: &LoadProject) -> SnapshotInput {
    let mut input = snapshot(location);
    // The role fixture published the location's first generation.
    input.generation = 2;
    let model = input.nodes["customers"].clone();
    let names: Vec<String> = (0..project.nodes)
        .map(|index| format!("orders_{index:05}"))
        .collect();
    input
        .nodes
        .extend(names.iter().map(|name| (name.clone(), model.clone())));
    let (members, rest) = names.split_at(project.members * project.member_nodes);
    let mut jobs: BTreeMap<String, Value> = BTreeMap::new();
    let member_jobs = group_jobs(
        (&mut input.nodes, &mut jobs),
        (
            "member",
            project.lanes,
            members.chunks(project.member_nodes),
        ),
    );
    let small_jobs = group_jobs(
        (&mut input.nodes, &mut jobs),
        (
            "job",
            project.lanes,
            rest[..project.jobs * project.job_nodes].chunks(project.job_nodes),
        ),
    );
    input.documents.insert("jobs".into(), json!(jobs));
    input.documents.insert(
        "groups".into(),
        json!({
            MEMBER_GROUP: {"description": "Every nightly member", "selection": members, "jobs": member_jobs},
            JOB_GROUP: {"description": "Every hourly job", "selection": &rest[..project.jobs * project.job_nodes], "jobs": small_jobs},
        }),
    );
    input
}

/// Add a job named `prefix` and its number for each of `selections` to `jobs`, its first model reading the last model of the job `lanes` before it, and return the group's jobs, each after that job.
fn group_jobs<'a>(
    (nodes, jobs): (
        &mut BTreeMap<String, SnapshotNode>,
        &mut BTreeMap<String, Value>,
    ),
    (prefix, lanes, selections): (&str, usize, impl Iterator<Item = &'a [String]>),
) -> BTreeMap<String, Vec<String>> {
    let mut group: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut previous: Vec<Option<(String, String)>> = vec![None; lanes];
    for (index, selection) in selections.enumerate() {
        let name = format!("{prefix}_{index:03}");
        jobs.insert(
            name.clone(),
            json!({"description": "Build orders", "selection": selection}),
        );
        let (after, read): (Vec<String>, Vec<String>) =
            previous[index % lanes].clone().into_iter().unzip();
        nodes
            .get_mut(&selection[0])
            .expect("first model")
            .definition["deps"] = json!(read);
        group.insert(name.clone(), after);
        previous[index % lanes] = Some((name, selection[selection.len() - 1].clone()));
    }
    group
}

/// `fingerprints` fingerprint records of the location's state, each its own.
fn fingerprint_pages(fingerprints: usize, page_size: usize) -> Vec<Vec<Value>> {
    let records: Vec<Value> = (0..fingerprints)
        .map(|index| {
            let mut record = history_record("fingerprint_lookup.json");
            record["event_id"] = json!(format!("orders-fingerprint-{index:06}"));
            record
        })
        .collect();
    records.chunks(page_size).map(<[Value]>::to_vec).collect()
}

/// A location publishing `project` on a fresh PostgreSQL store, with a reader session and a location token, and an API on a second handle on the store that adds `latency` to each statement; `None` unless the load scenario is asked for.
async fn open_load_location(project: &LoadProject, latency: Duration) -> Option<LoadLocation> {
    std::env::var_os(LOAD_SCENARIO)?;
    let fixture = open_test_store(Backend::Postgres).await?;
    migrate_store(&fixture.store).await.expect("migrate");
    let roles = role_fixture(&fixture.store).await;
    let location = roles.location_id;
    let baseline = load_snapshot(location, project);
    let published = publish_snapshot(&fixture.store, &baseline)
        .await
        .expect("publish the project");
    let session_id = Uuid::now_v7();
    report_location_health(
        &fixture.store,
        location,
        &LocationHealthReport {
            event_id: Uuid::now_v7(),
            session_id,
            target: TARGET.into(),
            health: LocationHealth::Heartbeat {},
        },
    )
    .await
    .expect("location session");
    let token = issue_token(
        &fixture.store,
        &roles.context,
        CredentialScope::Location {
            location_id: location,
        },
        Utc::now() + chrono::Duration::hours(1),
    )
    .await
    .expect("location token");
    let store = proxied_store(&fixture, latency).await;
    let output_folder = tempfile::tempdir().expect("run output folder");
    let api = start_api_with_facts(
        &store,
        crate::api::models::ApiAuthentication::default(),
        crate::api::models::ServerFacts {
            output: Some(output_store(&store, output_folder.path(), None)),
            ..Default::default()
        },
    )
    .await;
    snapshot_nodes(&store, published.snapshot_id)
        .await
        .expect("decode");
    Some(LoadLocation {
        fixture,
        store,
        api,
        output_folder,
        roles,
        baseline: Arc::new(baseline),
        published: (published.snapshot_id, published.generation),
        reader: (session_id, token.bearer),
    })
}

/// Stop the location's API and remove its store.
async fn close_load_location(location: LoadLocation) {
    stop_api(location.api).await;
    close_store(location.store).await;
    close_test_store(location.fixture).await;
}

/// Request a run of `group` as the location's administrator.
async fn request_group(location: &LoadLocation, group: &str) -> Uuid {
    let run_id = Uuid::now_v7();
    Box::pin(request_job_run(
        &location.store,
        (&location.roles.context, None),
        &JobRunRequest {
            run_id,
            location_id: location.roles.location_id,
            target: TARGET.into(),
            job_key: group.into(),
            reason: "Scheduled build".into(),
            priority: 0,
            window: None,
            full_refresh: false,
            select: Vec::new(),
            exclude: Vec::new(),
        },
    ))
    .await
    .expect("request the group");
    run_id
}

/// The location's history sync delivering `fingerprints` fingerprints in pages of `page_size` through the API, with the location's own client and its request timeout: how long each page took, and why it failed.
async fn deliver_fingerprints(
    location: &LoadLocation,
    (fingerprints, page_size): (usize, usize),
) -> Vec<(Duration, Option<String>)> {
    let client = connect_location_work(
        (&location.api.url, &location.reader.1),
        location.roles.location_id,
    )
    .expect("work client");
    let mut pages: Vec<(Duration, Option<String>)> = Vec::new();
    for records in fingerprint_pages(fingerprints, page_size) {
        let batch: MetadataBatch = serde_json::from_value(json!({
            "kind": "fingerprints", "session_id": location.reader.0,
            "generation": location.published.1, "records": records,
        }))
        .expect("fingerprint page");
        let sent = Instant::now();
        let delivered = client.sync_metadata(TARGET, &batch).await;
        pages.push((
            sent.elapsed(),
            delivered.err().map(|error| error.to_string()),
        ));
    }
    pages
}

/// The location's history sync delivering `fingerprints` fingerprints in pages of `page_size` through the API while the scheduler starts `project`'s member group, on a PostgreSQL store that adds `latency` to each statement; `None` unless the load scenario is asked for.
pub(crate) async fn history_sync_during_group_start(
    project: &LoadProject,
    fingerprints: (usize, usize),
    latency: Duration,
) -> Option<HistorySyncUnderLoad> {
    let location = open_load_location(project, latency).await?;
    let lease = acquire_lease(&location.store, (Uuid::now_v7(), None))
        .await
        .expect("elect")
        .expect("leader");
    let group_start = async {
        let started = Instant::now();
        request_group(&location, MEMBER_GROUP).await;
        Box::pin(advance_groups(
            &location.store,
            &lease,
            (&BTreeMap::new(), (location.roles.location_id, TARGET)),
        ))
        .await
        .expect("admit the group");
        started.elapsed()
    };
    let (group_started_in, pages) = tokio::join!(
        Box::pin(group_start),
        Box::pin(deliver_fingerprints(&location, fingerprints))
    );
    close_load_location(location).await;
    Some(HistorySyncUnderLoad {
        group_started_in,
        slowest_page: pages
            .iter()
            .map(|(took, _)| *took)
            .max()
            .unwrap_or_default(),
        failed_pages: pages.into_iter().filter_map(|(_, failed)| failed).collect(),
    })
}

impl RunLauncher for LoadLauncher {
    async fn poll(
        &mut self,
        store: &ControlStore,
        lease: Option<&SchedulerLease>,
    ) -> Result<(), ControlError> {
        let Some(lease) = lease else {
            return Ok(());
        };
        advance_groups(store, lease, (&BTreeMap::new(), (self.location, TARGET))).await?;
        self.active.retain(|worker| !worker.is_finished());
        for _ in self.active.len()..self.workers {
            let Some(claim) = claim_next_run(store, lease, &BTreeMap::new(), None).await? else {
                break;
            };
            let token = issue_token(
                store,
                &self.context,
                CredentialScope::Run {
                    run_id: claim.request.run_id,
                    claim_id: claim.claim_id,
                },
                Utc::now() + chrono::Duration::hours(1),
            )
            .await?;
            change_run(
                store,
                RunAuthority::Scheduler(lease),
                &RunChangeRequest {
                    event_id: Uuid::new_v5(&claim.claim_id, b"load-launched"),
                    run_id: claim.request.run_id,
                    claim_id: Some(claim.claim_id),
                    change: RunChange::Launched { container_id: None },
                },
            )
            .await?;
            let worker = simulated_worker(
                (self.api_url.clone(), token.bearer),
                claim,
                (self.baseline.clone(), self.failed_once.clone()),
            );
            let problems = self.problems.clone();
            self.active.push(tokio::spawn(async move {
                let failure = worker.await.err();
                lock(&problems).workers.extend(failure);
            }));
        }
        Ok(())
    }

    async fn shutdown(
        &mut self,
        _store: &ControlStore,
        _lease: Option<&SchedulerLease>,
    ) -> Result<(), ControlError> {
        for worker in self.active.drain(..) {
            drop(worker.await);
        }
        Ok(())
    }

    fn retrying(&mut self, error: &ControlError) {
        lock(&self.problems).scheduler.push(error.to_string());
    }
}

/// Returns once a simulated worker has stopped on an error.
async fn a_worker_failed(problems: &Mutex<LoadProblems>) {
    while lock(problems).workers.is_empty() {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

fn lock(problems: &Mutex<LoadProblems>) -> std::sync::MutexGuard<'_, LoadProblems> {
    problems.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A worker running `claim` as a real one reports it: it starts, then each node starts, prints a line and finishes about `NODE_TIME` later, and the run sends one Recall event before it ends. Its heartbeats run throughout. The first run of `FAILING_MEMBER` fails its last node; a run whose cancel is requested stops before its next node and ends cancelled.
async fn simulated_worker(
    (api_url, bearer): (String, String),
    claim: RunClaim,
    (baseline, failed_once): (Arc<SnapshotInput>, Arc<AtomicBool>),
) -> Result<(), String> {
    let client = connect_worker(&api_url, &bearer, (claim.request.run_id, claim.claim_id))
        .map_err(|error| error.to_string())?;
    let session = start_worker(&client, &baseline)
        .await
        .map_err(|error| format!("{:?} did not start: {error}", claim.request.job_key))?;
    let fails = claim.request.job_key.as_deref() == Some(FAILING_MEMBER)
        && !failed_once.swap(true, Ordering::SeqCst);
    let nodes = claim.request.selection.len();
    for (index, node) in claim.request.selection.iter().enumerate() {
        let false = session.cancel_requested() else {
            break;
        };
        let report = |change: RunChange| client.report(Uuid::now_v7(), change);
        report(RunChange::NodeStarted {
            node_key: node.clone(),
        })
        .await
        .map_err(|error| error.to_string())?;
        tokio::time::sleep(NODE_TIME).await;
        client
            .publish_output_batch(&OutputBatch {
                batch: index as u64,
                segments: vec![OutputSegment {
                    node_key: Some(format!("model:{node}")),
                    stream: OutputStream::Stdout,
                    text: format!("Built {node}\n"),
                    read_at: Utc::now(),
                    dropped_bytes: 0,
                }],
            })
            .await
            .map_err(|error| error.to_string())?;
        let outcome =
            [NodeOutcome::Success, NodeOutcome::Failed][usize::from(fails && index + 1 == nodes)];
        report(node_finished(node, outcome))
            .await
            .map_err(|error| error.to_string())?;
    }
    client
        .publish_recall(&recall_event(claim.claim_id))
        .await
        .map_err(|error| error.to_string())?;
    let outcome = [
        [RunOutcome::Success, RunOutcome::Failed][usize::from(fails)],
        RunOutcome::Cancelled,
    ][usize::from(session.cancel_requested())];
    client
        .report(
            Uuid::new_v5(&claim.claim_id, b"load-finished"),
            RunChange::Finished {
                outcome,
                reason: "The build ended".into(),
                reason_code: None,
                exit_code: Some(0),
            },
        )
        .await
        .map_err(|error| error.to_string())?;
    drop(session);
    Ok(())
}

/// One executor event of the run claimed as `claim_id`, as a worker's Recall writer delivers it.
fn recall_event(claim_id: Uuid) -> RecallBatch {
    let envelope = RowEnvelope {
        invocation_id: "execution".into(),
        invocation_started_at: Utc::now().to_rfc3339(),
        producer_version: "1.0.0".into(),
    };
    let event = json!({
        "event_id": claim_id.to_string(), "occurred_at": Utc::now().to_rfc3339(),
        "event_type": "statement_completed", "schema_version": 1, "producer": "executor",
        "statement_id": claim_id.to_string(),
        "payload": {"duration_ms": 12.5, "row_count": 9, "outcome": "success"}
    });
    let row = event_object_row(&envelope, event.as_object().expect("event object"))
        .expect("encode event");
    RecallBatch {
        invocation_id: envelope.invocation_id,
        records: vec![RecallRecord {
            table: row.table,
            values: table_spec(row.table)
                .columns
                .iter()
                .filter_map(|column| {
                    row.value(column.name)
                        .map(|value| (column.name.to_owned(), value.clone()))
                })
                .collect(),
        }],
    }
}

/// A count, named `n`, read from the store.
async fn count(store: &ControlStore, sql: &str, parameters: Vec<Parameter>) -> usize {
    rows(store, sql, parameters).await[0]["n"]
        .as_i64()
        .expect("count") as usize
}

/// The status of run `run_id`.
async fn status(store: &ControlStore, run_id: Uuid) -> String {
    rows(
        store,
        "SELECT status FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await[0]["status"]
        .as_str()
        .expect("status")
        .to_owned()
}

/// When the members of group `group` all ended and when the group did, waiting at most `limit`.
async fn group_ended(store: &ControlStore, group: Uuid, limit: Duration) -> (Instant, Instant) {
    let deadline = Instant::now() + limit;
    let mut members_ended: Option<Instant> = None;
    while Instant::now() < deadline && ACTIVE.contains(&status(store, group).await.as_str()) {
        let active = count(
            store,
            &format!(
                "SELECT count(*) AS n FROM sqb_runs WHERE parent_run_id=$1 AND status IN {ACTIVE_SQL}"
            ),
            vec![Parameter::Id(group)],
        )
        .await;
        members_ended = members_ended.or((active == 0).then(Instant::now));
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let now = Instant::now();
    (members_ended.unwrap_or(now), now)
}

/// A person's work while the groups run: three plans, a retry of the failed member once it fails, and, once `cancel_after` of the job group's jobs have ended, a cancel of its last job and then of the whole group.
async fn person(location: &LoadLocation, (members, jobs): (Uuid, Uuid), cancel_after: usize) {
    let (store, context) = (&location.store, &location.roles.context);
    let person = credentials(&location.roles.administrator);
    for nodes in [
        ["orders_00001", "orders_00002"],
        ["orders_04000", "orders_04001"],
        ["orders_04500", "orders_00007"],
    ] {
        request_person_plan(
            store,
            (context, person, &ExactKeyPlanner),
            (
                location.roles.location_id,
                TARGET,
                &plan_request(&["build", nodes[0], nodes[1]]),
            ),
        )
        .await
        .expect("plan");
    }
    let ended = format!(
        "SELECT count(*) AS n FROM sqb_runs WHERE parent_run_id=$1 AND status NOT IN {ACTIVE_SQL}"
    );
    while count(store, &ended, vec![Parameter::Id(jobs)]).await < cancel_after {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    request_member_cancel(
        store,
        (context, person),
        &CancelMemberRequest {
            event_id: Uuid::now_v7(),
            job_group_run_id: jobs,
            job_key: "job_039".into(),
            reason: "The hourly feed is late".into(),
            force: false,
        },
    )
    .await
    .expect("cancel a queued job");
    change_run(
        store,
        RunAuthority::Operator(context),
        &RunChangeRequest {
            event_id: Uuid::now_v7(),
            run_id: jobs,
            claim_id: None,
            change: RunChange::CancelRequested {
                actor: context.actor.clone(),
                reason: "Stop the hourly jobs".into(),
            },
        },
    )
    .await
    .expect("cancel the job group");
    let failed = "SELECT count(*) AS n FROM sqb_runs WHERE parent_run_id=$1 AND job_key=$2 AND status='failed'";
    while count(
        store,
        failed,
        vec![
            Parameter::Id(members),
            Parameter::Text(FAILING_MEMBER.into()),
        ],
    )
    .await
        == 0
    {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    request_member_retry(
        store,
        (context, person),
        &RetryMemberRequest {
            run_id: Uuid::now_v7(),
            job_group_run_id: members,
            job_key: FAILING_MEMBER.into(),
            scope: RetryMemberScope::UnfinishedNodes,
            reason: "Retried from the web UI".into(),
        },
    )
    .await
    .expect("retry the failed member");
}

/// Until `done`, ask for `/api/health` and the location's run list, as a load balancer and a person's open run page do, and count the runs unresponsive: the slowest answer to each, the most runs unresponsive at once, and every answer that was not a success.
async fn probe(
    location: &LoadLocation,
    done: &AtomicBool,
) -> ((Duration, Duration), usize, Vec<String>) {
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .expect("HTTP client");
    let health = format!("{}/api/health", location.api.url);
    let runs = format!(
        "{}/api/locations/{}/targets/{TARGET}/runs",
        location.api.url, location.roles.location_id
    );
    let bearer = location.roles.administrator.bearer.clone();
    let (mut slowest, mut unresponsive, mut refused) =
        ((Duration::ZERO, Duration::ZERO), 0, Vec::new());
    while !done.load(Ordering::SeqCst) {
        let sent = Instant::now();
        let answer = http.get(&health).send().await;
        slowest.0 = slowest.0.max(sent.elapsed());
        refused.extend(refusal("/api/health", answer));
        let sent = Instant::now();
        let answer = http.get(&runs).bearer_auth(&bearer).send().await;
        slowest.1 = slowest.1.max(sent.elapsed());
        refused.extend(refusal("run list", answer));
        unresponsive = unresponsive.max(
            count(
                &location.store,
                "SELECT count(*) AS n FROM sqb_runs WHERE status='unresponsive'",
                Vec::new(),
            )
            .await,
        );
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    (slowest, unresponsive, refused)
}

/// Why `answer` to `what` was not a success, if it was not.
fn refusal(what: &str, answer: reqwest::Result<reqwest::Response>) -> Option<String> {
    answer.map_or_else(
        |error| Some(format!("{what}: {error}")),
        |response| {
            (!response.status().is_success()).then(|| format!("{what}: {}", response.status()))
        },
    )
}

/// `project`'s member group and job group run on `workers` simulated workers through a real scheduler and API, while the location syncs `fingerprints`, a person plans, retries a failed member and cancels the job group, and probes read health and runs, on a PostgreSQL store that adds `latency` to each statement; `None` unless the load scenario is asked for.
pub(crate) async fn group_runs_under_load(
    project: &LoadProject,
    (workers, fingerprints): (usize, (usize, usize)),
    latency: Duration,
) -> Option<GroupRunsUnderLoad> {
    let location = open_load_location(project, latency).await?;
    let store = &location.store;
    let problems = Arc::new(Mutex::new(LoadProblems::default()));
    let (stop, shutdown) = watch::channel(false);
    let launcher = LoadLauncher {
        api_url: location.api.url.clone(),
        location: location.roles.location_id,
        context: location.roles.context.clone(),
        workers,
        baseline: location.baseline.clone(),
        active: Vec::new(),
        failed_once: Arc::new(AtomicBool::new(false)),
        problems: problems.clone(),
    };
    let scheduler = {
        let store = store.clone();
        tokio::spawn(async move {
            run_scheduler(
                &store,
                SchedulerState::new(Uuid::now_v7()),
                shutdown,
                launcher,
            )
            .await
        })
    };
    let done = AtomicBool::new(false);
    let scenario = async {
        let members = request_group(&location, MEMBER_GROUP).await;
        let jobs = request_group(&location, JOB_GROUP).await;
        let runs = async {
            let (pages, ()) = tokio::join!(
                Box::pin(deliver_fingerprints(&location, fingerprints)),
                Box::pin(person(&location, (members, jobs), 10)),
            );
            let ended = group_ended(store, members, Duration::from_secs(900)).await;
            group_ended(store, jobs, Duration::from_secs(60)).await;
            (pages, ended)
        };
        // A worker that stops on an error leaves its run active, so waiting for the groups would only time out; the outcome reports the worker's error instead.
        let (pages, ended) = tokio::select! {
            ran = Box::pin(runs) => ran,
            () = Box::pin(a_worker_failed(&problems)) => (Vec::new(), (Instant::now(), Instant::now())),
        };
        done.store(true, Ordering::SeqCst);
        (members, jobs, pages, ended)
    };
    let (
        (members, jobs, pages, (members_ended, group_ended_at)),
        (slowest_answers, most_unresponsive, refused_answers),
    ) = tokio::join!(Box::pin(scenario), Box::pin(probe(&location, &done)));
    stop.send(true).expect("stop the scheduler");
    scheduler
        .await
        .expect("scheduler task")
        .expect("scheduler stops cleanly");
    let succeeded = count(
        store,
        "SELECT count(DISTINCT n.node_key) AS n FROM sqb_run_nodes n JOIN sqb_runs r ON r.run_id=n.run_id WHERE r.parent_run_id=$1 AND n.status='success'",
        vec![Parameter::Id(members)],
    )
    .await;
    let outcome = GroupRunsOutcome {
        member_group: (status(store, members).await, succeeded),
        job_group: status(store, jobs).await,
        active_runs: count(
            store,
            &format!("SELECT count(*) AS n FROM sqb_runs WHERE status IN {ACTIVE_SQL}"),
            Vec::new(),
        )
        .await,
        most_unresponsive,
        refused_answers,
        failed_pages: pages.into_iter().filter_map(|(_, failed)| failed).collect(),
        problems: {
            let problems = lock(&problems);
            (problems.workers.clone(), problems.scheduler.clone())
        },
    };
    close_load_location(location).await;
    Some(GroupRunsUnderLoad {
        slowest_answers,
        finalised_in: group_ended_at - members_ended,
        outcome,
    })
}
