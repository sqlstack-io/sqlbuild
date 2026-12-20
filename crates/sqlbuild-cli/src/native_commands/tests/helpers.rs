use sqlbuild_orchestration::platform::models::LocationWorkScope;
use std::path::Path;
use std::sync::Mutex;

use chrono::{DateTime, TimeZone, Utc};
use serde_json::{Value, json};

use sqlbuild_orchestration::warehouse_metadata::constants::RECORD_HASH_PAGE;
use sqlbuild_orchestration::warehouse_metadata::models::{
    MetadataBatch, WarehouseHistoryKind, WarehouseStateLocation,
};
use uuid::Uuid;

use crate::argv::main::namespace_defaults::namespace_defaults;
use crate::argv::main::parse_cli_arguments::parse_cli_arguments;
use crate::argv::models::{ArgvOutcome, ArgvSettings};
use crate::native_commands::_helpers::command::argv_host::NativeArgvHost;
use crate::native_commands::_helpers::command::paths::location_watch;
use crate::native_commands::_helpers::location::execution::{
    acknowledge_metadata_page, close_metadata_reader, settle_publication,
};
use crate::native_commands::_helpers::location::history_reconcile::load_scan_tokens;
use crate::native_commands::_helpers::location::plan_reuse::remember_plan;
use crate::native_commands::main::_location_metadata::sync_location_metadata;
use crate::native_commands::models::{
    LocationMetadataPage, LocationMetadataSync, LocationServe, PlanKey, PlanReuse, PlanToKeep,
};
use crate::native_commands::tests::test_types::{FakeControl, FakeServer};
use crate::native_commands::types::LocationPlan;
use sqlbuild_orchestration::platform::main::work::connect_location_work::connect_location_work;
use sqlbuild_orchestration::platform::models::{
    ConnectionCheckTrigger, LocationWorkClient, LocationWorkPoll,
};

/// Parse `argv` onto the `CliNamespace` defaults with the native host.
pub(super) fn parse(argv: &[&str]) -> (ArgvOutcome, NativeArgvHost) {
    let argv: Vec<String> = argv.iter().map(|arg| (*arg).to_owned()).collect();
    let settings: ArgvSettings = ArgvSettings {
        columns: 100,
        use_color: false,
    };
    let mut host: NativeArgvHost = NativeArgvHost::default();
    let outcome: ArgvOutcome =
        parse_cli_arguments(&argv, namespace_defaults(), settings, &mut host);
    (outcome, host)
}

/// Create `directories` and write `files` beneath `root`.
pub(super) fn write_tree(root: &Path, directories: &[&str], files: &[(&str, &str)]) {
    for directory in directories {
        std::fs::create_dir_all(root.join(directory)).expect("create directory");
    }
    for (relative, contents) in files {
        std::fs::write(root.join(relative), contents).expect("write file");
    }
}

/// `sqb plan --json` output naming `count` changed models, each with `diff_line` as its query diff.
pub(super) fn plan_output(diff_line: &str, count: usize) -> Vec<u8> {
    let models: Vec<serde_json::Value> = (0..count)
        .map(|i| serde_json::json!({"name": format!("model_{i}"), "reason": "query_changed", "query_diff": [diff_line], "config_diff": ["+a"]}))
        .collect();
    serde_json::to_vec(&serde_json::json!({"selected_count": count, "models": models}))
        .expect("plan output")
}

/// Acknowledges `pages` complete, empty pages, each finishing the kind it was read for.
pub(super) fn acknowledge_complete_pages(
    state: LocationMetadataSync,
    pages: usize,
) -> LocationMetadataSync {
    (0..pages).fold(state, |mut state, _| {
        state.pending = Some(LocationMetadataPage {
            deliveries: 0,
            batch: MetadataBatch {
                kind: state.kind(),
                session_id: Uuid::nil(),
                generation: 1,
                records: Vec::new(),
                scan: None,
                last_page: false,
            },
            next_source_after: None,
        });
        acknowledge_metadata_page(state)
    })
}

/// One state location, for metadata sync tests.
pub(super) fn one_location() -> Vec<WarehouseStateLocation> {
    vec![WarehouseStateLocation {
        database: Some("analytics".into()),
        schema: "state".into(),
    }]
}

/// A location in `directory` served by an unreachable server.
pub(super) fn location_options(directory: &Path) -> LocationServe {
    LocationServe {
        project_dir: directory.to_path_buf(),
        server_url: "http://127.0.0.1:1".into(),
        location_id: Uuid::nil(),
        target: "development".into(),
        image_id: None,
        metadata_reconcile_seconds: 3600,
        recall_delivery_seconds: None,
        safety_sync_seconds: 1800,
        sync_retry_seconds: crate::native_commands::constants::METADATA_POLL_SECONDS,
        dev_events: false,
        plan_slots: 1,
    }
}

/// A location in `directory` whose `sqb debug` reports `wakes_compute` and whose every history read fails, published to an unreachable server: its options, script, work channel and the sync the publication starts.
pub(super) fn published_location(
    directory: &Path,
    wakes_compute: bool,
) -> (
    (LocationServe, std::path::PathBuf),
    (LocationWorkClient, LocationWorkPoll),
    LocationMetadataSync,
) {
    let (location, work, mut state) = republished_location(directory, wakes_compute, None);
    state.begin_sync(chrono::Utc::now());
    state.idle = false;
    (location, work, state)
}

/// A location in `directory` published again over the sync `previous` left, and the new sync.
pub(super) fn republished_location(
    directory: &Path,
    wakes_compute: bool,
    previous: Option<LocationMetadataSync>,
) -> (
    (LocationServe, std::path::PathBuf),
    (LocationWorkClient, LocationWorkPoll),
    LocationMetadataSync,
) {
    let script = directory.join(format!("location-{wakes_compute}"));
    write_script(
        &script,
        &format!(
            "#!/bin/sh\ncase \" $* \" in *\" debug \"*) echo '{{\"history_reads_wake_compute\": \
             {wakes_compute}, \"local_files\": [], \"missing_secrets\": 0}}'; exit 0;; esac\n\
             while read line; do echo '{{\"failed\":{{\"reason\":\"permission denied\",\"page_size\":false}}}}'; done\n"
        ),
    );
    let options = location_options(directory);
    let client = connect_location_work((&options.server_url, "token"), options.location_id)
        .expect("work client");
    let poll = LocationWorkPoll {
        session_id: Uuid::nil(),
        target: options.target.clone(),
        scope: LocationWorkScope::All,
        held: Vec::new(),
    };
    let (_, metadata, _) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(settle_publication(
            (&options, &script, ("token", Uuid::nil())),
            ((one_location(), 1), true, ConnectionCheckTrigger::Publish),
            (location_watch(directory), previous),
            std::future::pending(),
        ))
        .expect("no control error")
        .expect("not stopped");
    let state = metadata.expect("a connected publication starts a sync");
    ((options, script), (client, poll), state)
}

/// The plan key of a `--changed` plan of `select`.
pub(super) fn reuse_key(select: &[&str]) -> PlanKey {
    PlanKey {
        argv: vec!["plan".into(), "--json".into(), "--changed".into()],
        select: select.iter().map(|name| (*name).to_owned()).collect(),
        selection: Default::default(),
        consumption: true,
        jobs: Default::default(),
        given: Default::default(),
        upstream: Default::default(),
    }
}

/// A finished plan document, or a failed plan's error report.
pub(super) fn finished_plan(failed: bool) -> LocationPlan {
    let documents = [
        json!({
            "models": [{"name": "orders"}],
            "timings": {"planned_from": "synced_state", "total_seconds": 4.2,
                "steps": [{"name": "Detecting changes", "seconds": 4.2}]},
        }),
        json!({"error": {"code": "plan_failed", "message": "no plan"}}),
    ];
    (documents[usize::from(failed)].clone(), Default::default())
}

/// The bytes `finished_plan(false)` takes when kept: its document's and diffs' JSON text.
pub(super) fn finished_plan_bytes() -> usize {
    let (document, diffs) = finished_plan(false);
    serde_json::to_string(&document).expect("document").len()
        + serde_json::to_string(&diffs).expect("diffs").len()
}

/// The time the reuse tests plan at.
pub(super) fn reuse_clock() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, 2, 3, 4, 5)
        .single()
        .expect("time")
}

/// A plan of `select` to keep under `generation` and `version`, started at `reuse_clock`.
pub(super) fn plan_to_keep(generation: i64, version: &str, select: &[&str]) -> PlanToKeep {
    PlanToKeep {
        generation,
        version: version.to_owned(),
        key: reuse_key(select),
        planned_at: reuse_clock(),
    }
}

/// `count` finished plans of `model_<n>` under generation 1 and `copy-1`, oldest first, within `limits`.
pub(super) fn kept_plans(count: usize, limits: (usize, usize)) -> Mutex<Option<PlanReuse>> {
    let reuse: Mutex<Option<PlanReuse>> = Mutex::new(None);
    let (document, diffs) = finished_plan(false);
    for index in 0..count {
        remember_plan(
            (&reuse, limits),
            plan_to_keep(1, "copy-1", &[format!("model_{index}").as_str()]),
            (&document, &diffs),
        );
    }
    reuse
}

/// The file `orders_plan` is defined in, in the discovered-set tests.
pub(super) const PLAN_FILE: &str = "python/nodes/plan/node.py";

/// The stamps of `paths`, the ones in `edited` with another size.
pub(super) fn stamps(
    paths: &[&str],
    edited: &[&str],
) -> Vec<sqlbuild_cache::project_snapshot::models::PathStamp> {
    paths
        .iter()
        .map(|path| sqlbuild_cache::project_snapshot::models::PathStamp {
            relative_path: (*path).to_owned(),
            kind: "file",
            size: 1 + u64::from(edited.contains(path)),
            mtime_ns: 0,
            ctime_ns: 0,
            inode: 0,
            link: None,
        })
        .collect()
}

/// A published load whose `orders_plan`, checked every 15 minutes and defined in `PLAN_FILE`, has `ids`.
pub(super) fn discovered_load(ids: &[&str]) -> crate::native_commands::models::LocationLoad {
    use sqlbuild_orchestration::discovered_sets::main::record_attempt::record_attempt;
    use sqlbuild_orchestration::discovered_sets::models::{DiscoveredItem, DiscoveredResult};
    let at: DateTime<Utc> = Utc
        .with_ymd_and_hms(2026, 11, 21, 9, 0, 0)
        .single()
        .expect("a valid time");
    let result = DiscoveredResult {
        items: ids
            .iter()
            .map(|id| DiscoveredItem {
                id: (*id).to_owned(),
                depends_on: Vec::new(),
                args: std::collections::BTreeMap::new(),
            })
            .collect(),
        tags: std::collections::BTreeMap::new(),
        max_parallel: None,
    };
    let record = sqlbuild_orchestration::snapshots::models::SnapshotRecord {
        snapshot_id: Uuid::nil(),
        location_id: Uuid::nil(),
        target: "dev".to_owned(),
        generation: 1,
        manifest_digest: String::new(),
        published_at: at,
    };
    crate::native_commands::models::LocationLoad {
        published: Some(
            sqlbuild_orchestration::platform::models::PublishedGeneration {
                record,
                refresh_at: None,
                state_locations: Vec::new(),
                missing_secrets: Vec::new(),
                secrets_needed_by: std::collections::BTreeMap::new(),
            },
        ),
        rules: None,
        discovered: [(
            "orders_plan".to_owned(),
            record_attempt(None, Ok(result), (at, Some(900))),
        )]
        .into(),
        discover_files: [("orders_plan".to_owned(), PLAN_FILE.to_owned())].into(),
        error: None,
    }
}

/// The reply of a compile that failed, with the sets it had discovered by then, if any.
pub(super) fn failed_load(discovered: bool) -> crate::native_commands::models::LocationLoad {
    let mut load = discovered_load(&["a"]);
    load.published = None;
    load.discover_files.clear();
    load.discovered.retain(|_, _| discovered);
    load
}

/// An interpreter that reads nothing and never replies.
#[cfg(unix)]
pub(super) fn silent_compiler() -> crate::native_commands::models::LocationCompiler {
    scripted_compiler("exec sleep 600")
}

/// An interpreter that runs `script` in place of answering.
#[cfg(unix)]
pub(super) fn scripted_compiler(script: &str) -> crate::native_commands::models::LocationCompiler {
    let mut child = tokio::process::Command::new("sh")
        .args(["-c", script])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("silent interpreter");
    crate::native_commands::models::LocationCompiler {
        stdin: child.stdin.take().expect("interpreter input"),
        stdout: tokio::io::BufReader::new(child.stdout.take().expect("interpreter output")),
        child,
        python_sources: Vec::new(),
        environment: crate::native_commands::_helpers::location::env_reload::effective_environment(
        ),
        sinks: crate::native_commands::models::SinkTally::default(),
    }
}

/// A lookup that failed, as the location loop counts it; true when it is the one to report.
pub(crate) fn failed(lookups: &mut crate::native_commands::models::GenerationLookups) -> bool {
    lookups.failed()
}

/// A lookup the server answered with generation 4; never reported.
pub(crate) fn answered(lookups: &mut crate::native_commands::models::GenerationLookups) -> bool {
    lookups.answered(4);
    false
}

/// The client error of a request to a local server that takes the connection and never answers, so the request times out after 100 ms.
pub(super) fn timed_out_request() -> sqlbuild_orchestration::api::errors::ClientError {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("local port");
        let url = format!("http://{}", listener.local_addr().expect("address"));
        let server = tokio::spawn(async move {
            let (_connection, _) = listener.accept().await.expect("connection");
            std::future::pending::<()>().await;
        });
        let error = sqlbuild_orchestration::tls::main::client_builder::client_builder()
            .timeout(std::time::Duration::from_millis(100))
            .build()
            .expect("client")
            .get(&url)
            .send()
            .await
            .expect_err("no answer")
            .into();
        server.abort();
        error
    })
}

/// The client error of a request to a local port nothing listens on.
pub(super) fn refused_connection() -> sqlbuild_orchestration::api::errors::ClientError {
    let port: u16 = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("free local port")
        .port();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(
            sqlbuild_orchestration::tls::main::client_builder::client_builder()
                .build()
                .expect("client")
                .get(format!("http://127.0.0.1:{port}"))
                .send(),
        )
        .expect_err("no listener")
        .into()
}

/// The client error of a request a local server answered 200 with an HTML page instead of JSON.
pub(super) fn unreadable_answer() -> sqlbuild_orchestration::api::errors::ClientError {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("local port");
            let url = format!("http://{}", listener.local_addr().expect("address"));
            let application = axum::Router::new().fallback(|| async { "<html>signed out</html>" });
            drop(tokio::spawn(async move {
                axum::serve(listener, application).await
            }));
            sqlbuild_orchestration::tls::main::client_builder::client_builder()
                .build()
                .expect("client")
                .get(url)
                .send()
                .await
                .expect("an answer")
                .json::<Value>()
                .await
                .expect_err("not JSON")
                .into()
        })
}

/// The client error of a request a gateway refused with 502.
pub(super) fn gateway_refused_request() -> sqlbuild_orchestration::api::errors::ClientError {
    sqlbuild_orchestration::api::errors::ClientError::Rejected(reqwest::StatusCode::BAD_GATEWAY)
}

/// A work request refused for not being registered, at `now`; `Some(0)` when the location logs it.
pub(crate) fn refused_unregistered(
    refusals: &mut crate::native_commands::models::WorkRefusals,
    now: tokio::time::Instant,
) -> Option<u64> {
    refusals
        .failed("400 unregistered_instance", now)
        .then_some(0)
}

/// A work request the server couldn't take while busy, at `now`; `Some(0)` when the location logs it.
pub(crate) fn refused_busy(
    refusals: &mut crate::native_commands::models::WorkRefusals,
    now: tokio::time::Instant,
) -> Option<u64> {
    refusals.failed("503 busy", now).then_some(0)
}

/// A work request the server answered at `now`; the seconds the failures before it lasted, when it ends a streak.
pub(crate) fn accepted_work(
    refusals: &mut crate::native_commands::models::WorkRefusals,
    now: tokio::time::Instant,
) -> Option<u64> {
    refusals.accepted(now).map(|lasted| lasted.as_secs())
}

/// A server on a local port that answers `answers` in turn, then `200`, and how many it answered: an answer with a control database cause case carries the server's busy error body, any other `{"applied": applied}`.
pub(super) async fn answering_server(
    (answers, applied): (&'static [(u16, Option<&'static str>)], bool),
) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("local port");
    let url = format!("http://{}", listener.local_addr().expect("address"));
    let answered = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = answered.clone();
    let application = axum::Router::new().fallback(move || {
        let seen = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let (status, cause) = answers.get(seen).copied().unwrap_or((200, None));
        async move {
            (
                axum::http::StatusCode::from_u16(status).expect("status"),
                axum::Json(cause.map_or_else(
                    || json!({ "applied": applied }),
                    |case| {
                        json!({
                            "error": "All 10 control database connections were busy for 30 s",
                            "cause": { "case": case, "since": "2026-12-10T00:00:00Z" },
                        })
                    },
                )),
            )
        }
    });
    drop(tokio::spawn(async move {
        axum::serve(listener, application).await
    }));
    (url, answered)
}

/// A server on a local port that applies every JSON request and keeps its body.
pub(super) async fn recording_server() -> (
    String,
    std::sync::Arc<std::sync::Mutex<Vec<serde_json::Value>>>,
) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("local port");
    let url = format!("http://{}", listener.local_addr().expect("address"));
    let bodies = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let kept = bodies.clone();
    let application = axum::Router::new().fallback(move |body: axum::body::Bytes| {
        let kept = kept.clone();
        async move {
            let value: serde_json::Value = serde_json::from_slice(&body).expect("a JSON body");
            kept.lock().expect("received bodies").push(value);
            axum::Json(json!({ "applied": true }))
        }
    });
    drop(tokio::spawn(async move {
        axum::serve(listener, application).await
    }));
    (url, bodies)
}

/// A server on a local port that hands out `claim` on the first work poll and nothing after, applies every other request, and sends the kind of each work outcome reported to it; it also counts the polls it answered.
async fn claiming_server(
    claim: Value,
) -> (
    String,
    tokio::sync::mpsc::UnboundedReceiver<String>,
    std::sync::Arc<std::sync::atomic::AtomicUsize>,
) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("local port");
    let url = format!("http://{}", listener.local_addr().expect("address"));
    let (kept, outcomes) = tokio::sync::mpsc::unbounded_channel::<String>();
    let polls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = polls.clone();
    let unclaimed = std::sync::Arc::new(Mutex::new(Some(claim)));
    let application = axum::Router::new()
        .route(
            "/api/locations/{location_id}/work/poll",
            axum::routing::post(move || {
                let (counted, unclaimed) = (counted.clone(), unclaimed.clone());
                async move {
                    counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    axum::Json(unclaimed.lock().expect("claim").take().unwrap_or_default())
                }
            }),
        )
        .fallback(move |body: axum::body::Bytes| {
            let kept = kept.clone();
            async move {
                let body: Value = serde_json::from_slice(&body).unwrap_or_default();
                body["outcome"]["kind"]
                    .as_str()
                    .into_iter()
                    .for_each(|kind| drop(kept.send(kind.to_owned())));
                axum::Json(json!({ "applied": true }))
            }
        });
    drop(tokio::spawn(async move {
        axum::serve(listener, application).await
    }));
    (url, outcomes, polls)
}

/// The kind of outcome a plan slot reports for a plan on version `claimed`, claimed once a group plan gives back the one runtime it borrowed, when the published version the slot waited on was 1 and is `meanwhile` by the time it claims; `stopped: ...` when the slot ends with an error instead.
pub(super) fn slot_outcome_after_waiting((meanwhile, claimed): (Option<i64>, i64)) -> String {
    use crate::native_commands::_helpers::location::plan_runtimes::{borrow_idle, hold_runtimes};
    use crate::native_commands::_helpers::location::plan_slots::run_plan_slot;
    use crate::native_commands::models::{
        LocationRuntimeRequest, PlanRuntimes, PlanSlotClaims, PlanSlotInputs,
    };
    use futures_util::StreamExt;
    use std::sync::Arc;
    let directory = tempfile::tempdir().expect("project");
    let inputs = |generation: i64| {
        Arc::new(PlanSlotInputs {
            generation,
            rules: sqlbuild_cache::project_snapshot::models::SnapshotRules::default(),
            local_files: Vec::new(),
            output_folders: Vec::new(),
            observed: Vec::new(),
        })
    };
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(async {
            let mut options: LocationServe = location_options(directory.path());
            options.location_id = Uuid::now_v7();
            let session_id = Uuid::now_v7();
            let claim = json!({
                "request": {
                    "request_id": Uuid::now_v7(), "location_id": options.location_id,
                    "target": options.target, "reason": "Planned while a group plan borrowed every runtime",
                    "work": {"kind": "plan", "command": ["build"], "selection": [], "settings": {}, "fresh": true},
                },
                "generation": claimed, "claim_id": Uuid::now_v7(), "session_id": session_id,
                "lease_expires_at": Utc::now() + chrono::TimeDelta::seconds(60),
            });
            let (url, mut outcomes, _) = claiming_server(claim).await;
            options.server_url = url;
            let client = connect_location_work((&options.server_url, "token"), options.location_id)
                .expect("work client");
            let poll = LocationWorkPoll {
                session_id,
                target: options.target.clone(),
                scope: LocationWorkScope::Plans,
                held: Vec::new(),
            };
            let (runtime, mut requests) = tokio::sync::mpsc::channel::<LocationRuntimeRequest>(1);
            // No runtime answers: each request is dropped unanswered, which fails its plan.
            drop(tokio::spawn(
                futures_util::stream::poll_fn(move |context| requests.poll_recv(context))
                    .for_each(|request| async move { drop(request) }),
            ));
            let pool = PlanRuntimes {
                idle: Mutex::default(),
                returned: tokio::sync::Notify::new(),
                slots: std::sync::atomic::AtomicUsize::new(0),
                polling: std::sync::atomic::AtomicUsize::new(0),
            };
            let _held = hold_runtimes(&pool, vec![runtime]);
            let group = borrow_idle(&pool, 1);
            let (published, watched) = tokio::sync::watch::channel(Some(inputs(1)));
            let claims = PlanSlotClaims::default();
            let reported = async {
                published.send_replace(meanwhile.map(inputs));
                drop(group);
                outcomes.recv().await.expect("a reported outcome")
            };
            // The slot runs first, so it reads version 1 and waits for the borrowed runtime before the version moves on.
            tokio::select! {
                biased;
                stopped = run_plan_slot(
                    (&options, Path::new("location"), &pool),
                    (&client, &poll, &claims),
                    watched,
                ) => format!("stopped: {stopped:?}"),
                kind = tokio::time::timeout(std::time::Duration::from_secs(30), reported) => kind.expect("a reported outcome"),
            }
        })
}

/// How many work polls `slots` idle plan slots of one location send in `window` to a server with no plan for them, when the location's files change after `changed`, if given.
pub(super) fn idle_slot_polls(
    slots: usize,
    (window, changed): (std::time::Duration, Option<std::time::Duration>),
) -> usize {
    use crate::native_commands::_helpers::location::plan_runtimes::hold_runtimes;
    use crate::native_commands::_helpers::location::plan_slots::run_plan_slot;
    use crate::native_commands::models::{PlanRuntimes, PlanSlotClaims, PlanSlotInputs};
    let directory = tempfile::tempdir().expect("project");
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(async {
            let mut options: LocationServe = location_options(directory.path());
            options.location_id = Uuid::now_v7();
            let (url, _, polls) = claiming_server(Value::Null).await;
            options.server_url = url;
            let client = connect_location_work((&options.server_url, "token"), options.location_id)
                .expect("work client");
            let poll = LocationWorkPoll {
                session_id: Uuid::now_v7(),
                target: options.target.clone(),
                scope: LocationWorkScope::Plans,
                held: Vec::new(),
            };
            let (runtimes, _requests): (Vec<_>, Vec<_>) =
                (0..slots).map(|_| tokio::sync::mpsc::channel(1)).unzip();
            let pool = PlanRuntimes {
                idle: Mutex::default(),
                returned: tokio::sync::Notify::new(),
                slots: std::sync::atomic::AtomicUsize::new(0),
                polling: std::sync::atomic::AtomicUsize::new(0),
            };
            let _held = hold_runtimes(&pool, runtimes);
            let (published, watched) =
                tokio::sync::watch::channel(Some(std::sync::Arc::new(PlanSlotInputs {
                    generation: 1,
                    rules: sqlbuild_cache::project_snapshot::models::SnapshotRules::default(),
                    local_files: Vec::new(),
                    output_folders: Vec::new(),
                    observed: Vec::new(),
                })));
            let claims = PlanSlotClaims::default();
            let running = futures_util::future::try_join_all((0..slots).map(|_| {
                run_plan_slot(
                    (&options, Path::new("location"), &pool),
                    (&client, &poll, &claims),
                    watched.clone(),
                )
            }));
            // Without a change the timer never fires within the window.
            let change = async {
                tokio::time::sleep(changed.unwrap_or(std::time::Duration::MAX)).await;
                published.send_modify(|_| {});
                std::future::pending::<()>().await;
            };
            let stopped = tokio::time::timeout(window, async {
                tokio::select! {
                    stopped = running => stopped,
                    () = change => unreachable!("a change never ends"),
                }
            })
            .await;
            assert!(stopped.is_err(), "idle slots keep polling: {stopped:?}");
            polls.load(std::sync::atomic::Ordering::SeqCst)
        })
}

/// `kafka`'s interval with `accepted`, `delivered` and `failed` events.
pub(super) fn kafka(
    (accepted, delivered, failed): (u64, u64, u64),
) -> sqlbuild_orchestration::platform::models::LocationHealth {
    sqlbuild_orchestration::platform::models::LocationHealth::SinkDeliveries {
        sinks: vec![sqlbuild_orchestration::runs::models::SinkDelivery {
            name: "kafka".into(),
            accepted,
            delivered,
            dropped: 0,
            failed,
        }],
    }
}

/// What `plan` returns when the one plan request it sends is answered by an interpreter that runs `script`.
#[cfg(unix)]
pub(super) fn through_scripted_runtime<T>(
    script: &str,
    plan: impl AsyncFnOnce(
        &tokio::sync::mpsc::Sender<crate::native_commands::models::LocationRuntimeRequest>,
    ) -> T,
) -> T {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let mut compiler = scripted_compiler(script);
        let (requests, mut received) = tokio::sync::mpsc::channel(1);
        let answered = async move {
            let Some(crate::native_commands::models::LocationRuntimeRequest::Plan(request)) =
                received.recv().await
            else {
                unreachable!("each case sends one plan request")
            };
            let reply = crate::native_commands::_helpers::location::execution::exchange_reply::<
                serde_json::Value,
            >(
                &mut compiler,
                &request.request,
                (
                    "plan",
                    Some((
                        sqlbuild_orchestration::platform::constants::PLAN_PROGRESS_KEY,
                        &request.progress,
                    )),
                ),
            )
            .await;
            let _ = request.reply.send(reply.map_err(|error| error.to_string()));
        };
        let (planned, ()) = tokio::join!(
            async move {
                let planned = plan(&requests).await;
                drop(requests);
                planned
            },
            answered,
        );
        planned
    })
}

/// A janitor event of `one_location()`'s state table, as a location's reader returns it.
pub(super) fn state_event(event_id: &str) -> Value {
    json!({
        "state_database": "analytics", "state_schema": "state", "event_id": event_id,
        "schema_version": 1, "event_type": "archive", "occurred_at": "2026-02-03T04:05:06Z",
        "run_id": "cleanup-run", "relation_database": "analytics", "relation_schema": "state",
        "relation_type": "BASE TABLE", "original_name": "orders",
        "original_qualified_name": "analytics.state.orders", "archive_name": "_sqb_archive_orders",
        "archive_qualified_name": "analytics.state._sqb_archive_orders",
        "archived_at": "2026-01-02T03:04:05Z",
    })
}

/// A control server that answers reconcile requests from `control`, records every other request and accepts it.
pub(super) fn current_control(
    control: std::sync::Arc<std::sync::Mutex<FakeControl>>,
) -> axum::Router {
    let metadata = "/api/locations/{location}/targets/{target}/metadata";
    axum::Router::new()
        .route(
            &format!("{metadata}/record-hashes"),
            axum::routing::post(held_hashes_page),
        )
        .route(
            &format!("{metadata}/scan-tokens"),
            axum::routing::post(kept_tokens),
        )
        .route(
            &format!("{metadata}/watermark"),
            axum::routing::post(|| async { axum::Json(json!("2026-02-03T04:05:06Z")) }),
        )
        .fallback(accept_request)
        .with_state(control)
}

/// A control server older than its location: it records every request and knows none of the reconcile requests.
pub(super) fn older_control(
    control: std::sync::Arc<std::sync::Mutex<FakeControl>>,
) -> axum::Router {
    axum::Router::new()
        .fallback(
            |state: axum::extract::State<std::sync::Arc<std::sync::Mutex<FakeControl>>>,
             uri: axum::http::Uri,
             body: axum::body::Bytes| async move {
                drop(accept_request(state, uri, body).await);
                axum::http::StatusCode::NOT_FOUND
            },
        )
        .with_state(control)
}

/// One page of the held hashes after the request's cursor.
async fn held_hashes_page(
    axum::extract::State(control): axum::extract::State<
        std::sync::Arc<std::sync::Mutex<FakeControl>>,
    >,
    axum::Json(read): axum::Json<Value>,
) -> axum::Json<Value> {
    let control = control.lock().expect("fake control");
    let after: String = read["after"].as_str().unwrap_or_default().to_owned();
    let page: Vec<String> = control
        .held
        .iter()
        .filter(|hash| **hash > after)
        .take(RECORD_HASH_PAGE + 1)
        .cloned()
        .collect();
    let next: Option<String> =
        (page.len() > RECORD_HASH_PAGE).then(|| page[RECORD_HASH_PAGE - 1].clone());
    axum::Json(json!({
        "hashes": page.into_iter().take(RECORD_HASH_PAGE).collect::<Vec<_>>(),
        "next": next,
    }))
}

/// The change tokens the server keeps.
async fn kept_tokens(
    axum::extract::State(control): axum::extract::State<
        std::sync::Arc<std::sync::Mutex<FakeControl>>,
    >,
) -> axum::Json<Value> {
    axum::Json(json!({"tokens": control.lock().expect("fake control").tokens.clone()}))
}

/// Record a request and accept it.
async fn accept_request(
    axum::extract::State(control): axum::extract::State<
        std::sync::Arc<std::sync::Mutex<FakeControl>>,
    >,
    uri: axum::http::Uri,
    body: axum::body::Bytes,
) -> (axum::http::StatusCode, axum::Json<Value>) {
    let mut control = control.lock().expect("fake control");
    control.requests.push((
        uri.path().to_owned(),
        serde_json::from_slice(&body).unwrap_or(Value::Null),
    ));
    let scripted: usize =
        usize::from(uri.path().ends_with("/metadata")).min(control.page_answers.len());
    let status: u16 = control.page_answers.drain(..scripted).next().unwrap_or(200);
    let body: Value = [
        (200, json!({"applied": true})),
        (
            503,
            json!({
                "error": "All 10 control database connections were busy for 30 s",
                "cause": { "case": "pool_exhausted", "since": "2026-12-10T00:00:00Z" },
            }),
        ),
    ]
    .into_iter()
    .find(|(answer, _)| *answer == status)
    .map_or_else(
        || json!({"error": "the server failed partway through the page"}),
        |(_, body)| body,
    );
    (
        axum::http::StatusCode::from_u16(status).expect("status"),
        axum::Json(body),
    )
}

/// A published location whose reader answers its reads with `pages` in turn, and its sink checks with no sinks, synced `reads` times against `server` holding `control`, from its janitor events: the sync, what the server was sent, and the reads the reader got.
pub(super) fn reconciling_sync(
    (server, control): (FakeServer, FakeControl),
    (pages, reads): (&[Value], usize),
) -> (LocationMetadataSync, Vec<(String, Value)>, Vec<Value>) {
    let directory = tempfile::tempdir().expect("temporary directory");
    let ((options, _), (_, poll), mut state) = published_location(directory.path(), false);
    let reader = tempfile::tempdir().expect("reader directory");
    pages.iter().enumerate().for_each(|(index, page)| {
        std::fs::write(
            reader.path().join(format!("page-{index}.json")),
            format!("{page}\n"),
        )
        .expect("page");
    });
    let script = reader.path().join("reader");
    write_script(
        &script,
        &format!(
            "#!/bin/sh\nwhile read line; do case \"$line\" in *sink_deliveries*) \
             echo '{{\"sinks\":[]}}';; *) n=$(cat '{0}/reads' 2>/dev/null | wc -l); \
             printf '%s\\n' \"$line\" >> '{0}/reads'; cat \"{0}/page-$n.json\";; esac; done\n",
            reader.path().display()
        ),
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let control = std::sync::Arc::new(std::sync::Mutex::new(control));
    let application = server(control.clone());
    let url: String = runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("local port");
        let url = format!("http://{}", listener.local_addr().expect("address"));
        drop(tokio::spawn(async move {
            axum::serve(listener, application).await
        }));
        url
    });
    let client = connect_location_work((&url, "token"), options.location_id).expect("work client");
    let watch = location_watch(directory.path());
    state.index = WarehouseHistoryKind::ALL
        .iter()
        .position(|kind| *kind == WarehouseHistoryKind::JanitorEvents)
        .expect("kind is listed");
    state.reconcile = true;
    state.watermark_loaded = false;
    let (state, _) = runtime.block_on(load_scan_tokens(state, (&client, &poll), &options.target));
    let state = (0..reads).fold(state, |state, _| {
        let mut state = runtime
            .block_on(sync_location_metadata(
                state,
                (&options, &script, &watch),
                (&client, &poll),
                std::future::pending(),
            ))
            .expect("no control error")
            .expect("not stopped");
        state.next_at = tokio::time::Instant::now();
        state
    });
    let state = runtime
        .block_on(close_metadata_reader(state))
        .expect("reader closes");
    let requests = std::mem::take(&mut control.lock().expect("fake control").requests);
    let read_lines: Vec<Value> = std::fs::read_to_string(reader.path().join("reads"))
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).expect("read request"))
        .collect();
    (state, requests, read_lines)
}

/// A published location's sync, past its first plan, after `attempts` deliveries of one pending page to a server answering `answers`, then `{"applied": applied}`, with its slow-server streak set back by the failing period before attempt `aged_before` (from 0): the state, and after each attempt the seconds until the next one, rounded up, and whether the sync was failing.
pub(super) fn delivered_page(
    server: (&'static [(u16, Option<&'static str>)], bool),
    (attempts, aged_before): (usize, Option<usize>),
) -> (
    crate::native_commands::models::LocationMetadataSync,
    Vec<(u64, bool)>,
) {
    let directory = tempfile::tempdir().expect("temporary directory");
    let ((options, _), (_, poll), mut state) = published_location(directory.path(), false);
    state.take_replan();
    state.planned(true);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let (url, _) = runtime.block_on(answering_server(server));
    let client = connect_location_work((&url, "token"), options.location_id).expect("work client");
    state.pending = Some(crate::native_commands::models::LocationMetadataPage {
        deliveries: 0,
        batch: MetadataBatch {
            kind: sqlbuild_orchestration::warehouse_metadata::models::WarehouseHistoryKind::ALL
                [state.index],
            session_id: poll.session_id,
            generation: state.generation,
            records: vec![json!({})],
            scan: None,
            last_page: false,
        },
        next_source_after: None,
    });
    let mut waits: Vec<(u64, bool)> = Vec::new();
    for attempt in 0..attempts {
        let aged: i32 = i32::from(aged_before == Some(attempt));
        state.streak.slow_server.iter_mut().for_each(|slow| {
            slow.since -=
                crate::native_commands::constants::METADATA_SLOW_SERVER_FAILING_AFTER * aged;
        });
        state = runtime
            .block_on(
                crate::native_commands::_helpers::location::sync_outcomes::deliver_metadata_page(
                    state,
                    &options.target,
                    (&client, &poll),
                    (tokio::time::Instant::now(), std::future::pending()),
                ),
            )
            .expect("no control error")
            .expect("not stopped");
        waits.push((
            state
                .next_at
                .saturating_duration_since(tokio::time::Instant::now())
                .as_secs_f64()
                .ceil() as u64,
            state.streak.failing_since.is_some(),
        ));
        state.next_at = tokio::time::Instant::now();
    }
    (state, waits)
}

/// The slots a plan slot takes from a pool of `runtimes` plan runtimes: first, then again after it gives that one back ahead of `group_borrows` runtimes a group plan borrowed meanwhile.
pub(super) fn lent_slots(runtimes: usize, group_borrows: usize) -> (usize, usize) {
    use crate::native_commands::_helpers::location::plan_runtimes::{
        borrow_idle, hold_runtimes, lend_runtime,
    };
    let pool = crate::native_commands::models::PlanRuntimes {
        idle: std::sync::Mutex::default(),
        returned: tokio::sync::Notify::new(),
        slots: std::sync::atomic::AtomicUsize::new(0),
        polling: std::sync::atomic::AtomicUsize::new(0),
    };
    let _held = hold_runtimes(
        &pool,
        (0..runtimes)
            .map(|_| tokio::sync::mpsc::channel(1).0)
            .collect(),
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime");
    let first = runtime.block_on(lend_runtime(&pool));
    let first_slot: usize = first.runtimes[0].slot;
    let group = borrow_idle(&pool, group_borrows);
    drop(first);
    drop(group);
    let again = runtime.block_on(lend_runtime(&pool));
    (first_slot, again.runtimes[0].slot)
}

/// Plan `jobs` as one group across its own fake runtime and `idle` more idle in a pool, each fake answering its share after a pause by failing each member with its job's name, and reporting each of `steps` for each member a moment after starting it: the jobs in the order their plans came back and each step reported, then the most fakes planning at once and the idle runtimes left.
pub(super) fn planned_across(
    (idle, steps): (usize, &'static [&'static str]),
    jobs: &[&str],
) -> ((Vec<String>, Vec<String>), (usize, usize)) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let counts = (
            std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
        );
        let mut runtimes = Vec::new();
        for _ in 0..=idle {
            let (runtime, received) = tokio::sync::mpsc::channel(1);
            tokio::spawn(fake_group_runtime(received, counts.clone(), steps));
            runtimes.push(runtime);
        }
        let own = runtimes.remove(0);
        let pool = crate::native_commands::models::PlanRuntimes {
            idle: std::sync::Mutex::default(),
            returned: tokio::sync::Notify::new(),
            slots: std::sync::atomic::AtomicUsize::new(0),
            polling: std::sync::atomic::AtomicUsize::new(0),
        };
        let held = crate::native_commands::_helpers::location::plan_runtimes::hold_runtimes(
            &pool, runtimes,
        );
        let steps: std::cell::RefCell<Vec<String>> = std::cell::RefCell::default();
        let members: Vec<serde_json::Value> = jobs
            .iter()
            .map(|job| serde_json::json!({"job": job}))
            .collect();
        let planned = crate::native_commands::_helpers::location::group_plan::plan_members(
            (&pool, &own),
            (&serde_json::json!({}), &members),
            |step: &str| steps.borrow_mut().push(step.to_owned()),
            std::future::pending(),
        )
        .await
        .expect("plan")
        .expect("not stopped");
        let planned_jobs: Vec<String> = planned
            .iter()
            .map(|(document, _)| {
                document["error"]["message"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect();
        let left: usize = pool.idle.lock().expect("pool").len();
        drop(held);
        (
            (planned_jobs, steps.into_inner()),
            (counts.1.load(std::sync::atomic::Ordering::SeqCst), left),
        )
    })
}

/// A runtime that answers each group plan it is sent after a pause, counting the plans it is in the middle of in `planning`, the most at once across fakes in `peak`, and each plan's member count in `shares`; it starts its members one at a time, reporting each of `steps` for a member, a moment apart, before the next.
async fn fake_group_runtime(
    mut received: tokio::sync::mpsc::Receiver<
        crate::native_commands::models::LocationRuntimeRequest,
    >,
    (planning, peak, shares): (
        std::sync::Arc<std::sync::atomic::AtomicUsize>,
        std::sync::Arc<std::sync::atomic::AtomicUsize>,
        std::sync::Arc<std::sync::Mutex<Vec<usize>>>,
    ),
    steps: &'static [&'static str],
) {
    use futures_util::StreamExt;
    use std::sync::atomic::Ordering::SeqCst;
    let pause = || tokio::time::sleep(std::time::Duration::from_millis(10));
    futures_util::stream::poll_fn(move |context| received.poll_recv(context))
        .for_each(|request| {
            let (planning, peak, shares) = (planning.clone(), peak.clone(), shares.clone());
            async move {
                let crate::native_commands::models::LocationRuntimeRequest::Plan(request) = request
                else {
                    return;
                };
                peak.fetch_max(planning.fetch_add(1, SeqCst) + 1, SeqCst);
                let members: Vec<serde_json::Value> = request.request
                    [sqlbuild_orchestration::platform::constants::GROUP_PLAN_REQUEST]["members"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                shares.lock().expect("shares").push(members.len());
                for (index, member) in members.iter().enumerate() {
                    let _ = request.progress.send(
                serde_json::json!({"member": index + 1, "of": members.len(), "job": member["job"]}),
            );
                    for step in steps {
                        pause().await;
                        let _ = request.progress.send(serde_json::json!({"step": step}));
                        pause().await;
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                planning.fetch_sub(1, SeqCst);
                let replies: Vec<serde_json::Value> = members
        .iter()
        .map(|member| serde_json::json!({"failed": {"code": "planned", "message": member["job"]}}))
        .collect();
                let _ = request
                    .reply
                    .send(Ok(serde_json::json!({"members": replies})));
            }
        })
        .await;
}

/// Writes `body` to `path` as an executable script from a child process, as the launcher tests copy their forwarder: this process never holds a write handle to it, so a test forking in parallel can't inherit one and make the script's launch fail with ETXTBSY.
pub(super) fn write_script(path: &Path, body: &str) {
    let status = std::process::Command::new("sh")
        .args([
            "-c",
            "printf '%s' \"$2\" > \"$1\" && chmod 755 \"$1\"",
            "sh",
        ])
        .arg(path)
        .arg(body)
        .status()
        .expect("run sh");
    assert!(
        status.success(),
        "write the script {}: {status:?}",
        path.display()
    );
}

#[cfg(target_os = "linux")]
/// The bytes this thread has passed to `write` so far.
pub(super) fn written_here() -> usize {
    let io = std::fs::read_to_string("/proc/thread-self/io").expect("this thread's I/O counters");
    io.lines()
        .find_map(|line| line.strip_prefix("wchar: "))
        .and_then(|bytes| bytes.trim().parse().ok())
        .expect("a wchar counter")
}

#[cfg(target_os = "linux")]
/// The way scripts were written before: in this process, which holds the file open while it writes.
pub(super) fn write_in_process(path: &Path, body: &str) {
    std::fs::write(path, body).expect("script");
    let mut permissions = std::fs::metadata(path).expect("metadata").permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
    std::fs::set_permissions(path, permissions).expect("executable");
}

/// Hold `runtimes` plan runtimes in a pool, let a slot take one and give it back, as serving does before it ends, then end the hold: whether each runtime's channel is still open before the hold ends and after.
pub(super) fn runtimes_after_the_hold(runtimes: usize) -> (Vec<bool>, Vec<bool>) {
    use crate::native_commands::_helpers::location::plan_runtimes::{borrow_idle, hold_runtimes};
    use crate::native_commands::models::LocationRuntimeRequest;
    use tokio::sync::mpsc::{Receiver, channel, error::TryRecvError};
    let pool = crate::native_commands::models::PlanRuntimes {
        idle: std::sync::Mutex::default(),
        returned: tokio::sync::Notify::new(),
        slots: std::sync::atomic::AtomicUsize::new(0),
        polling: std::sync::atomic::AtomicUsize::new(0),
    };
    let (senders, mut receivers): (Vec<_>, Vec<Receiver<LocationRuntimeRequest>>) =
        (0..runtimes).map(|_| channel(1)).unzip();
    let held = hold_runtimes(&pool, senders);
    drop(borrow_idle(&pool, 1));
    let open = |receivers: &mut Vec<Receiver<LocationRuntimeRequest>>| -> Vec<bool> {
        receivers
            .iter_mut()
            .map(|receiver| !matches!(receiver.try_recv(), Err(TryRecvError::Disconnected)))
            .collect()
    };
    let before = open(&mut receivers);
    drop(held);
    (before, open(&mut receivers))
}

/// Plan slots of one location holding each of `versions` in turn, each slot's plan still running as the next slot replaces the held copy: the version each slot reports with the version in the file its runtime reads, then how many of those files remain once the plans end.
pub(super) fn copies_read_by_slots(versions: &[&str]) -> (Vec<(String, String)>, usize) {
    use crate::native_commands::_helpers::location::held_copy::hold_copy;
    let held = Mutex::new(None);
    let mut options: LocationServe = location_options(Path::new("."));
    options.location_id = Uuid::now_v7();
    let plans: Vec<_> = versions
        .iter()
        .map(|version| {
            hold_copy(&held, &options, 1, (preview_copy(version), false)).expect("hold the copy")
        })
        .collect();
    let read: Vec<(String, String)> = plans
        .iter()
        .map(|plan| (plan.version.clone(), copy_version(&plan.path)))
        .collect();
    let paths: Vec<std::path::PathBuf> = plans.iter().map(|plan| plan.path.clone()).collect();
    drop(plans);
    let left: usize = paths.iter().filter(|path| path.exists()).count();
    forget_held_copy(held);
    (read, left)
}

/// A location holding `copy-1` whose plan slot is told it is unchanged, after other slots held each of `replaced_by`: the version the slot's pinned copy reports with the version in its file, or `None` when the slot must read the copy again.
pub(super) fn pinned_when_unchanged(replaced_by: &[&str]) -> Option<(String, String)> {
    use crate::native_commands::_helpers::location::held_copy::{held_copy, hold_copy, pin_held};
    let held = Mutex::new(None);
    let mut options: LocationServe = location_options(Path::new("."));
    options.location_id = Uuid::now_v7();
    let hold = |version: &str| {
        drop(hold_copy(&held, &options, 1, (preview_copy(version), false)).expect("hold the copy"));
    };
    hold("copy-1");
    let known = held_copy(&held, (&options.target, 1), false).expect("copy-1 is held");
    for version in replaced_by {
        hold(version);
    }
    let pinned = pin_held(&held, &known)
        .expect("pin the copy")
        .map(|pinned| (pinned.version.clone(), copy_version(&pinned.path)));
    forget_held_copy(held);
    pinned
}

/// Two concurrent plan slots and the versions each sent to the server before pinning its copy.
pub(super) fn concurrent_copy_reads(consumption: [bool; 2]) -> Vec<Option<String>> {
    use crate::native_commands::_helpers::location::group_plan::read_copy;
    use crate::native_commands::_helpers::location::held_copy::HELD_COPY;
    use sqlbuild_orchestration::warehouse_metadata::models::PreviewCopyRead;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(async {
            let mut options = location_options(Path::new("."));
            options.location_id = Uuid::now_v7();
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("port");
            let url = format!("http://{}", listener.local_addr().expect("address"));
            let client =
                connect_location_work((&url, "token"), options.location_id).expect("client");
            let session = Uuid::now_v7();
            let (sent, mut received) = tokio::sync::mpsc::unbounded_channel();
            let app = axum::Router::new().route(
                "/api/locations/{location}/targets/{target}/metadata/preview-copy",
                axum::routing::post(move |axum::Json(read): axum::Json<PreviewCopyRead>| {
                    let mut copy = preview_copy("current");
                    assert_eq!((read.session_id, read.generation), (session, 1));
                    copy.unchanged = read.known_version.as_deref() == Some("current");
                    sent.send(read.known_version).expect("record version");
                    async move { axum::Json(copy) }
                }),
            );
            let server = tokio::spawn(async move { axum::serve(listener, app).await });
            let source = ((&client, session, 1), None);
            let read =
                |needs_history| read_copy(&options, source, needs_history, std::future::pending());
            let (first, second) = tokio::join!(biased; read(consumption[0]), read(consumption[1]));
            let first = first
                .expect("first read")
                .expect("active")
                .expect("first pin");
            let second = second
                .expect("second read")
                .expect("active")
                .expect("second pin");
            assert_ne!(first.path, second.path);
            assert_eq!(copy_version(&first.path), "current");
            assert_eq!(copy_version(&second.path), "current");
            let cancelled = read_copy(&options, source, false, std::future::ready(Ok(()))).await;
            assert!(cancelled.expect("shutdown").is_none());
            server.abort();
            forget_held_copy(Mutex::new(HELD_COPY.lock().expect("held").take()));
            std::iter::from_fn(|| received.try_recv().ok()).collect()
        })
}

/// A synced copy at `version` with no records.
fn preview_copy(version: &str) -> sqlbuild_orchestration::warehouse_metadata::models::PreviewCopy {
    sqlbuild_orchestration::warehouse_metadata::models::PreviewCopy {
        synced_at: None,
        relations: Vec::new(),
        fingerprints: Vec::new(),
        latest_runs: Vec::new(),
        observations: Vec::new(),
        consumption: Vec::new(),
        version: version.into(),
        unchanged: false,
        migrations: None,
        old_name_views: None,
    }
}

/// The version of the copy in the file at `path`, as a plan runtime reads it.
fn copy_version(path: &Path) -> String {
    let text: String = std::fs::read_to_string(path).expect("read the copy file");
    serde_json::from_str::<sqlbuild_orchestration::warehouse_metadata::models::PreviewCopy>(&text)
        .expect("parse the copy file")
        .version
}

/// Remove the held copy file a test left.
fn forget_held_copy(held: Mutex<Option<crate::native_commands::models::HeldCopy>>) {
    held.into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .into_iter()
        .for_each(|held| drop(std::fs::remove_file(held.path)));
}

/// A 67-member group claimed by one of `slots` plan slots while `busy` other slots stay planning and the rest poll for work whose empty answers each take `poll`: the group plans in the claiming slot's runtime, dealt by [`plan_members`] right after its own poll, while the polling slots still hold theirs. Each fake runtime takes a moment per member. The jobs in the order their plans came back, the member count of each call the group made, smallest first, and the runtimes left idle once it planned.
pub(super) fn contended_group(
    (slots, busy): (usize, usize),
    poll: std::time::Duration,
) -> (Vec<String>, Vec<usize>, usize) {
    use crate::native_commands::_helpers::location::group_plan::plan_members;
    use crate::native_commands::_helpers::location::plan_runtimes::{
        borrow_idle, hold_runtimes, lend_runtime,
    };
    use crate::native_commands::_helpers::location::plan_slots::{poll_counted, run_plan_slot};
    use crate::native_commands::models::{PlanRuntimes, PlanSlotClaims, PlanSlotInputs};
    let directory = tempfile::tempdir().expect("project");
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(async {
            let mut options: LocationServe = location_options(directory.path());
            options.location_id = Uuid::now_v7();
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("port");
            options.server_url = format!("http://{}", listener.local_addr().expect("address"));
            let application = axum::Router::new().route(
                "/api/locations/{location_id}/work/poll",
                axum::routing::post(move || async move {
                    tokio::time::sleep(poll).await;
                    axum::Json(Value::Null)
                }),
            );
            drop(tokio::spawn(async move {
                axum::serve(listener, application).await
            }));
            let client = connect_location_work((&options.server_url, "token"), options.location_id)
                .expect("work client");
            let poll = LocationWorkPoll {
                session_id: Uuid::now_v7(),
                target: options.target.clone(),
                scope: LocationWorkScope::Plans,
                held: Vec::new(),
            };
            let counts = (
                std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
                std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
                std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            );
            let mut runtimes = Vec::new();
            for _ in 0..slots {
                let (runtime, received) = tokio::sync::mpsc::channel(1);
                tokio::spawn(fake_group_runtime(received, counts.clone(), &["step"]));
                runtimes.push(runtime);
            }
            let pool = PlanRuntimes {
                idle: std::sync::Mutex::default(),
                returned: tokio::sync::Notify::new(),
                slots: std::sync::atomic::AtomicUsize::new(0),
                polling: std::sync::atomic::AtomicUsize::new(0),
            };
            let _held = hold_runtimes(&pool, runtimes);
            let (_published, watched) =
                tokio::sync::watch::channel(Some(std::sync::Arc::new(PlanSlotInputs {
                    generation: 1,
                    rules: sqlbuild_cache::project_snapshot::models::SnapshotRules::default(),
                    local_files: Vec::new(),
                    output_folders: Vec::new(),
                    observed: Vec::new(),
                })));
            let claims = PlanSlotClaims::default();
            let jobs: Vec<String> = (0..67).map(|job| format!("job_{job:02}")).collect();
            let members: Vec<Value> = jobs.iter().map(|job| json!({"job": job})).collect();
            let group = async {
                let lent = lend_runtime(&pool).await;
                let _planning = borrow_idle(&pool, busy);
                let _ = poll_counted(&client, &poll, &claims.polling)
                    .await
                    .expect("poll");
                let planned = plan_members(
                    (&pool, &lent.runtimes[0].requests),
                    (&json!({}), &members),
                    |_: &str| {},
                    std::future::pending(),
                )
                .await
                .expect("plan")
                .expect("not stopped");
                let idle: usize = pool.idle.lock().expect("pool").len();
                (planned, idle)
            };
            let others = futures_util::future::try_join_all((1 + busy..slots).map(|_| {
                run_plan_slot(
                    (&options, Path::new("location"), &pool),
                    (&client, &poll, &claims),
                    watched.clone(),
                )
            }));
            let (planned, idle) = tokio::select! {
                biased;
                planned = group => planned,
                stopped = others, if slots > 1 + busy => panic!("slots stopped: {stopped:?}"),
            };
            let planned_jobs: Vec<String> = planned
                .iter()
                .map(|(document, _)| {
                    document["error"]["message"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned()
                })
                .collect();
            (
                planned_jobs,
                {
                    let mut shares: Vec<usize> = counts.2.lock().expect("shares").clone();
                    shares.sort_unstable();
                    shares
                },
                idle,
            )
        })
}
