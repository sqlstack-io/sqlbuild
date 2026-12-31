//! A target aged to production size, served by a real API, and what each page of the web UI costs to read from it. `pages.json` holds the reads each page makes, recorded from the UI with `ui/scripts/record-page-reads.mjs`; this replays them as a signed-in person, in one tab or several at once, idle or while a group run writes its progress, and reports what the server recorded for them.

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use std::time::{Duration, Instant};
use tokio::task::JoinHandle;

use chrono::Utc;
use futures_util::future::{OptionFuture, join_all};
use reqwest::{Client, RequestBuilder, Response, StatusCode, header};
use uuid::Uuid;

use crate::api::tests::statement_counts_helpers::wide_input;
use crate::api::tests::test_types::{AgedTarget, PageCost, PageReadsTestCase};
use crate::api::tests::warehouse_history_helpers::{ORIGIN, seed_target};
use crate::control_store::tests::aged_store::helpers::{seed_recall_history, seed_target_history};
use crate::control_store::tests::store_test_types::Backend;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

/// The reads of each page, by visit: `first`, `refresh`, and `tab <label>` for each tab it opens.
pub(crate) type PageReads = BTreeMap<String, BTreeMap<String, Vec<String>>>;

/// How long PostgreSQL may keep a connection's table statistics before it reports them, once the connection is idle.
const STATISTICS_FLUSH: Duration = Duration::from_millis(10_500);

/// The server runtime's worker threads.
const SERVER_THREADS: usize = 4;

/// The stack each thread polls on: an unoptimised build's server and seeding frames need more than a thread's default 2 MiB.
const STACK_BYTES: usize = 8 * 1024 * 1024;

/// The replayed run's events, numbered `$3` to `$4` by the dialect's series and IDs `{uuid}`, in invocation order from `$2`, all at `$1` under invocation `$6` of run `$5`, of the types its page follows: the run queued, then an attempt started and completed for each of its nodes in turn, the `wide_` models numbered from `$7`.
const RUN_EVENTS: &str = "INSERT INTO recall_events (event_id, invocation_sequence, occurred_at, \
    event_type, event_kind, severity, producer, event_schema_version, run_id, resource_kind, \
    resource_name, payload, invocation_id, invocation_started_at, schema_version, \
    producer_version, ingested_at, content_hash) \
    SELECT {uuid}, $2 + i - $3, $1, CASE WHEN i = $3 THEN 'run_queued' WHEN (i - $3) % 2 = 1 \
    THEN 'resource_attempt_started' ELSE 'resource_attempt_completed' END, 'runtime', 'info', \
    'scheduler', 1, $5, 'model', \
    'wide_' || substr(CAST(10000 + $7 + (i - $3 + 1) / 2 - 1 AS TEXT), 2), '{}', $6, $1, 1, '1', \
    $1, 'run'";

/// `future` on a runtime with worker threads of its own, as a server has, so ten tabs' reads are answered at once rather than queued behind one another on the test's thread.
pub(crate) fn on_server_runtime<T>(future: impl Future<Output = T>) -> T {
    stacker::grow(STACK_BYTES, || {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(SERVER_THREADS)
            .thread_stack_size(STACK_BYTES)
            .enable_all()
            .build()
            .expect("server runtime")
            .block_on(Box::pin(future))
    })
}

pub(crate) fn page_reads() -> PageReads {
    serde_json::from_str(include_str!("pages.json")).expect("recorded page reads")
}

/// A store holding `test_case`'s history for the wide target, its people and a live reader session; nothing runs ANALYZE, as nothing does on a production store.
pub(crate) async fn aged_target(store: &ControlStore, test_case: &PageReadsTestCase) -> AgedTarget {
    let (location, session_id) = seed_target(store).await;
    // Keyed by kind and name, as a published project's nodes are, so the reads that split a key find its name.
    let keyed = |names: &serde_json::Value| {
        serde_json::json!(
            names
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
                .map(|name| format!("model:{name}"))
                .collect::<Vec<String>>()
        )
    };
    let mut input = wide_input(location);
    input.nodes = std::mem::take(&mut input.nodes)
        .into_iter()
        .map(|(name, mut node)| {
            node.definition["deps"] = keyed(&node.definition["deps"]);
            (format!("model:{name}"), node)
        })
        .collect();
    let jobs = input
        .documents
        .get_mut("jobs")
        .and_then(serde_json::Value::as_object_mut);
    for job in jobs.into_iter().flat_map(|jobs| jobs.values_mut()) {
        job["selection"] = keyed(&job["selection"]);
    }
    let group = &mut input.documents.entry("groups".into()).or_default()["nightly"];
    group["selection"] = keyed(&group["selection"]);
    let published = publish_snapshot(store, &input)
        .await
        .expect("wide snapshot");
    seed_recall_history(store, test_case.dialect, test_case.events, 0).await;
    seed_target_history(
        store,
        test_case.dialect,
        (
            (location, "development"),
            session_id,
            (published.snapshot_id, published.generation),
        ),
        &test_case.history,
    )
    .await;
    let runs = rows(
        store,
        "SELECT run_id FROM sqb_runs WHERE requested_by = 'history' ORDER BY queued_at DESC",
        vec![],
    )
    .await;
    let run: Uuid = serde_json::from_value(runs[0]["run_id"].clone()).expect("latest history run");
    // The run's nodes are one job's slice of the snapshot's sorted keys, `model:wide_` and four digits in a row.
    let numbers: Vec<i64> = rows_of(
        store,
        "SELECT node_key FROM sqb_run_nodes WHERE run_id = $1 ORDER BY node_key",
        vec![Parameter::Id(run)],
    )
    .await
    .iter()
    .map(|key| {
        key.trim_start_matches("model:wide_")
            .parse()
            .expect("a wide node")
    })
    .collect();
    assert_eq!(
        numbers,
        (numbers[0]..numbers[0] + numbers.len() as i64).collect::<Vec<i64>>(),
        "the replayed run's nodes are numbered in a row"
    );
    write(
        store,
        &format!("{RUN_EVENTS} {}", test_case.dialect.series)
            .replace("{uuid}", test_case.dialect.uuid),
        vec![
            Parameter::Time(Utc::now() - chrono::TimeDelta::minutes(5)),
            Parameter::Integer(0),
            Parameter::Integer(test_case.events + 1),
            Parameter::Integer(test_case.events + 1 + 2 * numbers.len() as i64),
            Parameter::Text(run.to_string()),
            Parameter::Text(format!("scheduler/{run}")),
            Parameter::Integer(numbers[0]),
        ],
    )
    .await;
    let keys = rows_of(
        store,
        "SELECT node_key FROM sqb_snapshot_nodes WHERE snapshot_id = $1",
        vec![Parameter::Id(published.snapshot_id)],
    )
    .await;
    let triggers = rows(
        store,
        "SELECT trigger_id FROM sqb_triggers WHERE name = 'job_00_daily'",
        vec![],
    )
    .await;
    AgedTarget {
        location,
        run,
        snapshot: published.snapshot_id,
        node_keys: keys,
        trigger: serde_json::from_value(triggers[0]["trigger_id"].clone())
            .expect("the first job's schedule"),
    }
}

/// `read`'s path with the aged target's values in place of the names the recording gave them, or `None` when it names something the target has none of.
pub(crate) fn resolved(read: &str, target: &AgedTarget) -> Option<String> {
    let path = read.strip_prefix("GET ")?;
    let node = target
        .node_keys
        .iter()
        .find(|key| key.ends_with(":wide_1000"))?
        .clone();
    let resolved = [
        ("{location}", target.location.to_string()),
        ("{target}", "development".to_owned()),
        ("{run}", target.run.to_string()),
        ("{node}", node),
        ("{job}", "job_00".to_owned()),
        ("{job_group}", "nightly".to_owned()),
        ("{check}", "wide_1000.valid".to_owned()),
        ("{trigger}", target.trigger.to_string()),
        ("{snapshot}", target.snapshot.to_string()),
    ]
    .into_iter()
    .fold(path.to_owned(), |path, (name, value)| {
        path.replace(name, &value)
    });
    (!resolved.contains('{')).then_some(resolved)
}

/// Visit `page` with its `visit` reads from `tabs` tabs at once, as `cookie`'s person: each tab sends every read together, as a browser does on load.
pub(crate) async fn visit(
    (store, url, cookie): (&ControlStore, &str, &str),
    (page, visit_name, reads): (&str, &str, &[String]),
    (tabs, during_run, count_rows): (usize, bool, bool),
) -> PageCost {
    // A read that takes longer than this is reported as failed rather than holding the measurement.
    let client = Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .expect("client");
    eprintln!(
        "Visiting {page} ({visit_name}), {tabs} tab(s){}",
        if during_run {
            " during a group run"
        } else {
            ""
        }
    );
    tokio::time::sleep(STATISTICS_FLUSH * u32::from(count_rows)).await;
    let rows_before = OptionFuture::from(count_rows.then(|| rows_read(store)))
        .await
        .flatten();
    let started_at = Utc::now() - chrono::TimeDelta::milliseconds(1);
    let tab_results = join_all((0..tabs).map(|_| {
        let client = client.clone();
        async move {
            let started = Instant::now();
            let answers = join_all(reads.iter().map(|path| {
                let client = client.clone();
                async move {
                    let sent = Instant::now();
                    let response = request(&client, &format!("{url}{path}"), cookie)
                        .header(header::ACCEPT_ENCODING, "gzip")
                        .send()
                        .await
                        .ok();
                    let status = response
                        .as_ref()
                        .map_or(StatusCode::GATEWAY_TIMEOUT, Response::status);
                    let bytes = OptionFuture::from(response.map(Response::bytes))
                        .await
                        .and_then(Result::ok)
                        .map_or(0, |body| body.len());
                    let elapsed = sent.elapsed().as_millis();
                    // A failed read is asked again uncompressed, so the report can say why.
                    let reason = OptionFuture::from((!status.is_success()).then(|| {
                        failure_reason(request(&client, &format!("{url}{path}"), cookie))
                    }))
                    .await
                    .unwrap_or_default();
                    (path.clone(), status, bytes, reason, elapsed)
                }
            }))
            .await;
            (started.elapsed().as_millis(), answers)
        }
    }))
    .await;
    let mut cost = PageCost {
        page: page.to_owned(),
        visit: visit_name.to_owned(),
        tabs,
        during_run,
        ..PageCost::default()
    };
    for (wall_ms, answers) in tab_results {
        cost.wall_ms = cost.wall_ms.max(wall_ms);
        for (path, status, bytes, reason, ms) in answers {
            cost.requests += 1;
            cost.bytes += bytes;
            cost.failed.extend(
                (!answered(&path, status, &reason)).then(|| format!("{status} {path}: {reason}")),
            );
            // The first of equally slow reads stays the slowest.
            cost.slowest =
                std::cmp::min_by_key(std::mem::take(&mut cost.slowest), (path, ms), |(_, ms)| {
                    std::cmp::Reverse(*ms)
                });
        }
    }
    // Rows are counted before the visit's requests are looked up, so the lookups don't count.
    tokio::time::sleep(STATISTICS_FLUSH * u32::from(count_rows)).await;
    cost.rows_read = OptionFuture::from(count_rows.then(|| rows_read(store)))
        .await
        .flatten()
        .zip(rows_before)
        .map(|(after, before)| after - before);
    let (statements, store_ms) = recorded(store, started_at, cost.requests).await;
    cost.statements = statements;
    cost.store_ms = store_ms;
    cost
}

/// A signed-in read of `url` as the web UI sends it.
fn request(client: &Client, url: &str, cookie: &str) -> RequestBuilder {
    client
        .get(url)
        .header(header::HOST, "control.example.com")
        .header(header::ORIGIN, ORIGIN)
        .header("cookie", cookie)
}

/// What the server answered `request` with, or why it didn't answer.
async fn failure_reason(request: RequestBuilder) -> String {
    let answer = request.send().await;
    let error = answer.as_ref().err().map(ToString::to_string);
    OptionFuture::from(answer.ok().map(Response::text))
        .await
        .and_then(Result::ok)
        .or(error)
        .unwrap_or_default()
}

/// Whether `path` answered: with its body, or for `/api/health` with its report `body` while a component other than the control database is degraded, as the aged target's location, which never reports, is once silent for 90 seconds.
fn answered(path: &str, status: StatusCode, body: &str) -> bool {
    let degraded = serde_json::from_str::<serde_json::Value>(body)
        .is_ok_and(|report| report["status"] == "degraded");
    status == StatusCode::OK
        || (path == "/api/health" && status == StatusCode::SERVICE_UNAVAILABLE && degraded)
}

/// The store statements and store time the server recorded for the `requests` it answered since `since`, once it has recorded them all; it records them in batches after answering, and every one, as this server keeps requests of any length.
async fn recorded(
    store: &ControlStore,
    since: chrono::DateTime<Utc>,
    requests: usize,
) -> (i64, i64) {
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut recorded = (0, 0);
    for _ in 0_u64.. {
        let found = rows(
            store,
            "SELECT COUNT(*) AS requests, CAST(SUM(store_statements) AS BIGINT) AS statements, \
             CAST(SUM(store_ms) AS BIGINT) AS ms \
             FROM recall_server_requests WHERE requested_at >= $1",
            vec![Parameter::Time(since)],
        )
        .await;
        let number = |field: &str| found[0][field].as_i64().unwrap_or_default();
        recorded = (number("statements"), number("ms"));
        let false = number("requests") >= requests as i64 else {
            break;
        };
        assert!(
            Instant::now() < deadline,
            "the server recorded {} of the visit's {requests} requests",
            number("requests")
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    recorded
}

/// Rows PostgreSQL has read from the store's tables, by sequential scans and index fetches, as its statistics stand; SQLite keeps no such count.
async fn rows_read(store: &ControlStore) -> Option<i64> {
    let rows = rows(
        store,
        "SELECT CAST(SUM(seq_tup_read + COALESCE(idx_tup_fetch, 0)) AS BIGINT) AS rows_read \
         FROM pg_stat_user_tables",
        vec![],
    )
    .await;
    rows[0]["rows_read"].as_i64()
}

/// Until the returned switch is set, then the returned writer ends, group runs on `target`, each requested as its latest history run was, write their progress: a finished node every 20 ms, each in a write of its own with the next storage ID, as workers report them, and each run ends once its nodes have.
pub(crate) fn run_group(
    store: &ControlStore,
    target: &AgedTarget,
) -> (Arc<AtomicBool>, JoinHandle<()>) {
    let stop = Arc::new(AtomicBool::new(false));
    let (store, stopping) = (store.clone(), stop.clone());
    let (template, keys) = (target.run, target.node_keys.clone());
    let writer = tokio::spawn(async move {
        // Past every storage ID the seeded history used.
        let mut storage_id = 1_000_000_000_i64;
        // Each pass is a group run of its own, so no node is reported twice for one run.
        for _ in 0_u64.. {
            let false = stopping.load(Ordering::Relaxed) else {
                break;
            };
            let run_id = Uuid::now_v7();
            write(
                &store,
                "INSERT INTO sqb_runs (run_id, location_id, target, snapshot_id, kind, origin, job_key, \
                 root_run_id, requested_by, selection_json, request_json, write_set_digest, status, \
                 queued_at, started_at, node_counts_json, ignored_audit_failures, last_event_storage_id) \
                 SELECT $1, location_id, target, snapshot_id, 'group', 'schedule', 'nightly', $1, \
                 'scheduler', selection_json, request_json, write_set_digest, 'running', $2, $2, '{}', \
                 0, 0 FROM sqb_runs WHERE run_id = $3",
                vec![
                    Parameter::Id(run_id),
                    Parameter::Time(Utc::now()),
                    Parameter::Id(template),
                ],
            )
            .await;
            for key in &keys {
                let false = stopping.load(Ordering::Relaxed) else {
                    break;
                };
                storage_id += 1;
                write(
                    &store,
                    "INSERT INTO sqb_run_nodes (run_id, node_key, status, writes, kind, started_at, \
                     ended_at, rows_affected, warning_count, finished_storage_id, changed_storage_id) \
                     VALUES ($1, $2, 'success', TRUE, 'node', $3, $3, 100, 0, $4, $4)",
                    vec![
                        Parameter::Id(run_id),
                        Parameter::Text(key.clone()),
                        Parameter::Time(Utc::now()),
                        Parameter::Integer(storage_id),
                    ],
                )
                .await;
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            write(
                &store,
                "UPDATE sqb_runs SET status = 'success', ended_at = $2 WHERE run_id = $1",
                vec![Parameter::Id(run_id), Parameter::Time(Utc::now())],
            )
            .await;
        }
    });
    (stop, writer)
}

/// A markdown table of `costs`, the costliest page first by store time, then rows read.
pub(crate) fn report(description: &str, costs: &[PageCost]) -> String {
    let mut sorted: Vec<&PageCost> = costs.iter().collect();
    sorted.sort_by_key(|cost| std::cmp::Reverse((cost.store_ms, cost.rows_read.unwrap_or(0))));
    let mut table = format!(
        "### {description}\n\n| Page | Visit | Tabs | Group run | Requests | Statements | Store ms | Rows read | KB sent | Wall ms | Slowest read (ms) |\n|---|---|---|---|---|---|---|---|---|---|---|\n"
    );
    for cost in sorted {
        table.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {:.1} | {} | {} ({}) |\n",
            cost.page,
            cost.visit,
            cost.tabs,
            if cost.during_run { "yes" } else { "no" },
            cost.requests,
            cost.statements,
            cost.store_ms,
            cost.rows_read
                .map_or("–".to_owned(), |rows| rows.to_string()),
            cost.bytes as f64 / 1024.0,
            cost.wall_ms,
            cost.slowest
                .0
                .split('?')
                .next()
                .unwrap_or_default()
                .rsplit("/development")
                .next()
                .unwrap_or_default(),
            cost.slowest.1,
        ));
    }
    table
}

/// Whether `backend` can say how many rows a visit read.
pub(crate) fn counts_rows(backend: Backend) -> bool {
    matches!(backend, Backend::Postgres)
}

async fn rows(
    store: &ControlStore,
    sql: &str,
    parameters: Vec<Parameter>,
) -> Vec<serde_json::Value> {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, rows) = query(transaction, sql, parameters).await.expect("read");
    commit(transaction).await.expect("commit");
    rows.into_iter().map(|row| serde_json::json!(row)).collect()
}

async fn rows_of(store: &ControlStore, sql: &str, parameters: Vec<Parameter>) -> Vec<String> {
    rows(store, sql, parameters)
        .await
        .iter()
        .filter_map(|row| {
            row.as_object()?
                .values()
                .next()?
                .as_str()
                .map(str::to_owned)
        })
        .collect()
}

async fn write(store: &ControlStore, sql: &str, parameters: Vec<Parameter>) {
    let transaction = begin(store, TransactionMode::Write).await.expect("begin");
    let (transaction, _) = query(transaction, sql, parameters).await.expect("write");
    commit(transaction).await.expect("commit");
}
