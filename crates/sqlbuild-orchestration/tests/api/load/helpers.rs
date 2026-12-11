//! A production-sized project on a networked PostgreSQL control store: every statement pays a round trip, as it does on a hosted database, while a location syncs its history and a large job group starts.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::Duration;

use chrono::Utc;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::time::Instant;
use uuid::Uuid;

use crate::api::tests::helpers::{start_api, stop_api};
use crate::api::tests::test_types::{HistorySyncUnderLoad, LoadProject};
use crate::credentials::main::tokens::issue_token::issue_token;
use crate::credentials::models::CredentialScope;
use crate::credentials::tests::role_helpers::role_fixture;
use crate::platform::main::health::report_location_health::report_location_health;
use crate::platform::main::work::connect_location_work::connect_location_work;
use crate::platform::models::{LocationHealth, LocationHealthReport};
use crate::runs::main::execution::advance_groups::advance_groups;
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::models::JobRunRequest;
use crate::runs::tests::helpers::snapshot;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes;
use crate::snapshots::models::{SnapshotInput, SnapshotNode};
use crate::store::main::migrate_store::migrate_store;
use crate::store::main::open_store::open_store;
use crate::store::models::ControlStore;
use crate::store::tests::store_helpers::{close_store, close_test_store, open_test_store};
use crate::store::tests::store_test_types::{Backend, TestStore};
use crate::warehouse_metadata::models::MetadataBatch;
use crate::warehouse_metadata::tests::helpers::history_record;

/// Set to run the control store load scenario; it takes minutes, so the ordinary suite leaves it out.
const LOAD_SCENARIO: &str = "SQLBUILD_TEST_CONTROL_STORE_LOAD";
/// The location's target.
const TARGET: &str = "development";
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

/// A project of `project.nodes` models: `project.members` jobs of `project.member_nodes` models each in one group, and `project.jobs` jobs of `project.job_nodes` models in another, each job after the one before it in its group.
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
        ("member", members.chunks(project.member_nodes)),
    );
    let small_jobs = group_jobs(
        (&mut input.nodes, &mut jobs),
        (
            "job",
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

/// Add a job named `prefix` and its number for each of `selections` to `jobs`, its first model reading the last model of the job before it, and return the group's jobs, each after the one before it.
fn group_jobs<'a>(
    (nodes, jobs): (
        &mut BTreeMap<String, SnapshotNode>,
        &mut BTreeMap<String, Value>,
    ),
    (prefix, selections): (&str, impl Iterator<Item = &'a [String]>),
) -> BTreeMap<String, Vec<String>> {
    let mut group: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut previous: Option<(String, String)> = None;
    for (index, selection) in selections.enumerate() {
        let name = format!("{prefix}_{index:03}");
        jobs.insert(
            name.clone(),
            json!({"description": "Build orders", "selection": selection}),
        );
        let (after, read): (Vec<String>, Vec<String>) = previous.clone().into_iter().unzip();
        nodes
            .get_mut(&selection[0])
            .expect("first model")
            .definition["deps"] = json!(read);
        group.insert(name.clone(), after);
        previous = Some((name, selection[selection.len() - 1].clone()));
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

/// The location's history sync delivering `fingerprints` fingerprints in pages of `page_size` through the API while the scheduler starts `project`'s member group, on a PostgreSQL store that adds `latency` to each statement; `None` unless the load scenario is asked for.
pub(crate) async fn history_sync_during_group_start(
    project: &LoadProject,
    (fingerprints, page_size): (usize, usize),
    latency: Duration,
) -> Option<HistorySyncUnderLoad> {
    std::env::var_os(LOAD_SCENARIO)?;
    let fixture = open_test_store(Backend::Postgres).await?;
    migrate_store(&fixture.store).await.expect("migrate");
    let roles = role_fixture(&fixture.store).await;
    let location = roles.location_id;
    let published = publish_snapshot(&fixture.store, &load_snapshot(location, project))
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
    let api = start_api(&store).await;
    let lease = acquire_lease(&store, (Uuid::now_v7(), None))
        .await
        .expect("elect")
        .expect("leader");
    snapshot_nodes(&store, published.snapshot_id)
        .await
        .expect("decode");
    let request = JobRunRequest {
        run_id: Uuid::now_v7(),
        location_id: location,
        target: TARGET.into(),
        job_key: MEMBER_GROUP.into(),
        reason: "Nightly build".into(),
        priority: 0,
        window: None,
        full_refresh: false,
        select: Vec::new(),
        exclude: Vec::new(),
    };
    let group_start = async {
        let started = Instant::now();
        Box::pin(request_job_run(&store, (&roles.context, None), &request))
            .await
            .expect("request the group");
        Box::pin(advance_groups(
            &store,
            &lease,
            (&BTreeMap::new(), (location, TARGET)),
        ))
        .await
        .expect("admit the group");
        started.elapsed()
    };
    let client = connect_location_work((&api.url, &token.bearer), location).expect("work client");
    let sync = async {
        let mut pages: Vec<(Duration, Option<String>)> = Vec::new();
        for records in fingerprint_pages(fingerprints, page_size) {
            let batch: MetadataBatch = serde_json::from_value(json!({
                "kind": "fingerprints", "session_id": session_id,
                "generation": published.generation, "records": records,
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
    };
    let (group_started_in, pages) = tokio::join!(Box::pin(group_start), Box::pin(sync));
    stop_api(api).await;
    close_store(store).await;
    close_test_store(fixture).await;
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
