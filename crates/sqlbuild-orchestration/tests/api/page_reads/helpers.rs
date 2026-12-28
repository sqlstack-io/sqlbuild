//! A target aged to production size, served by a real API, and what each page of the web UI costs to read from it. `pages.json` holds the reads each page makes, recorded from the UI with `ui/scripts/record-page-reads.mjs`; this replays them as a signed-in person, in one tab or several at once, idle or while a group run writes its progress, and reports what the server recorded for them.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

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

pub(crate) fn page_reads() -> PageReads {
    serde_json::from_str(include_str!("pages.json")).expect("recorded page reads")
}

/// A store holding `test_case`'s history for the wide target, its people and a live reader session; nothing runs ANALYZE, as nothing does on a production store.
pub(crate) async fn aged_target(store: &ControlStore, test_case: &PageReadsTestCase) -> AgedTarget {
    let (location, session_id) = seed_target(store).await;
    let published = publish_snapshot(store, &wide_input(location))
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
    let rows = rows(
        store,
        "SELECT run_id FROM sqb_runs WHERE requested_by = 'history' ORDER BY queued_at DESC",
        vec![],
    )
    .await;
    let run = serde_json::from_value(rows[0]["run_id"].clone()).expect("latest history run");
    let keys = rows_of(
        store,
        "SELECT node_key FROM sqb_snapshot_nodes WHERE snapshot_id = $1",
        vec![Parameter::Id(published.snapshot_id)],
    )
    .await;
    AgedTarget {
        location,
        run,
        snapshot: published.snapshot_id,
        node_keys: keys,
    }
}

/// `read`'s path with the aged target's values in place of the names the recording gave them, or `None` when it names something the target has none of.
pub(crate) fn resolved(read: &str, target: &AgedTarget) -> Option<String> {
    let path = read.strip_prefix("GET ")?;
    let node = format!(
        "model:{}",
        target
            .node_keys
            .iter()
            .find(|key| key.ends_with("wide_1000"))?
    );
    let resolved = [
        ("{location}", target.location.to_string()),
        ("{target}", "development".to_owned()),
        ("{run}", target.run.to_string()),
        ("{node}", node),
        ("{job}", "job_00".to_owned()),
        ("{job_group}", "nightly".to_owned()),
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
            cost.failed
                .extend((!answered(&path, status)).then(|| format!("{status} {path}: {reason}")));
            // The first of equally slow reads stays the slowest.
            cost.slowest =
                std::cmp::min_by_key(std::mem::take(&mut cost.slowest), (path, ms), |(_, ms)| {
                    std::cmp::Reverse(*ms)
                });
        }
    }
    let (statements, store_ms) = recorded(store, started_at, cost.requests).await;
    cost.statements = statements;
    cost.store_ms = store_ms;
    tokio::time::sleep(STATISTICS_FLUSH * u32::from(count_rows)).await;
    cost.rows_read = OptionFuture::from(count_rows.then(|| rows_read(store)))
        .await
        .flatten()
        .zip(rows_before)
        .map(|(after, before)| after - before);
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

/// Whether `path` answered: with its body, or for `/api/health` with its report while a component is degraded, as the aged target's location, which never reports, is once silent for 90 seconds.
fn answered(path: &str, status: StatusCode) -> bool {
    status == StatusCode::OK || (path == "/api/health" && status == StatusCode::SERVICE_UNAVAILABLE)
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

/// While the returned switch is unset, a running group run on `target` writes its progress: a finished node every 20 ms, each in a write of its own, as workers report them.
pub(crate) fn run_group(store: &ControlStore, target: &AgedTarget) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let (store, stopping) = (store.clone(), stop.clone());
    let (location, snapshot, keys) = (target.location, target.snapshot, target.node_keys.clone());
    tokio::spawn(async move {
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
                 VALUES ($1, $2, 'development', $3, 'group', 'schedule', 'nightly', $1, 'scheduler', \
                 '[]', '{}', 'running', 'running', $4, $4, '{}', 0, 0)",
                vec![
                    Parameter::Id(run_id),
                    Parameter::Id(location),
                    Parameter::Id(snapshot),
                    Parameter::Time(Utc::now()),
                ],
            )
            .await;
            for key in &keys {
                let false = stopping.load(Ordering::Relaxed) else {
                    break;
                };
                write(
                    &store,
                    "INSERT INTO sqb_run_nodes (run_id, node_key, status, writes, kind, started_at, \
                     ended_at, rows_affected, warning_count) VALUES ($1, $2, 'success', TRUE, 'node', \
                     $3, $3, 100, 0)",
                    vec![
                        Parameter::Id(run_id),
                        Parameter::Text(key.clone()),
                        Parameter::Time(Utc::now()),
                    ],
                )
                .await;
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    });
    stop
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
