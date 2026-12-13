//! A large synthetic project republished while people watch its node states and a load balancer polls `/livez`.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use reqwest::header;
use serde_json::{Value, json};
use sqlbuild_recall::records::main::sha256_hex::sha256_hex;
use sqlx_postgres::{PgConnectOptions, PgPoolOptions};
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

use crate::api::models::{ApiAuthentication, HumanLogin};
use crate::api::tests::changes_helpers::{opened, request_person_feed};
use crate::api::tests::helpers::{start_api_with_authentication, stop_api};
use crate::api::tests::node_states_helpers::orders_snapshot;
use crate::api::tests::test_types::RepublishLoad;
use crate::credentials::tests::role_helpers::role_fixture;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::models::{SnapshotInput, SnapshotNode};
use crate::store::_helpers::copy_count::take_copies;
use crate::store::main::migrate_store::migrate_store;
use crate::store::tests::store_helpers::{
    close_test_store, in_own_process, open_test_store, shared,
};
use crate::store::tests::store_test_types::Backend;

/// Concurrent readers of the node states while the republish lands.
const READERS: usize = 4;
/// The server runtime's worker threads.
const SERVER_THREADS: usize = 4;
/// How often the sampler looks for sessions idle in a transaction.
const SAMPLE_EVERY: Duration = Duration::from_millis(50);

/// The republish measured in a child process running only `test`, a test's full path, on a runtime with worker threads of its own, as a server has, so one request's work never stalls another's open transaction; `None` without PostgreSQL.
pub(crate) fn measured_in_own_process(test: &str, nodes: usize) -> Option<RepublishLoad> {
    in_own_process(test, || {
        shared(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(SERVER_THREADS)
                .enable_all()
                .build()
                .expect("server runtime")
                .block_on(Box::pin(republish_under_load(nodes)))
        })
    })
}

/// Publish a project of `nodes` models while its node states are watched, then republish every definition changed while `/livez` and node-state reads keep coming, counting the whole-snapshot copies the republish makes.
async fn republish_under_load(nodes: usize) -> Option<RepublishLoad> {
    let fixture = open_test_store(Backend::Postgres).await?;
    let store = &fixture.store;
    migrate_store(store).await.expect("migrate");
    let roles = role_fixture(store).await;
    let location = roles.location_id;
    let (first, second) = (
        large_snapshot(location, nodes, 2),
        large_snapshot(location, nodes, 3),
    );
    let api = start_api_with_authentication(
        store,
        ApiAuthentication {
            login: HumanLogin::Password("https://control.example.com".into()),
            ..ApiAuthentication::default()
        },
    )
    .await;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .expect("HTTP client");
    let admin = roles.administrator.bearer.clone();
    let states_url = format!(
        "{}/api/control/locations/{location}/targets/development/node-states",
        api.url
    );
    let feed =
        opened(request_person_feed(&client, &api, (location, "development", &admin)).await).await;
    let first = publish_snapshot(store, &first)
        .await
        .expect("first publication");
    assert!(
        states_show(&client, (&states_url, &admin), first.snapshot_id).await,
        "the first publication's node states load"
    );
    let _ = take_copies();
    let stop = Arc::new(AtomicBool::new(false));
    let livez = tokio::spawn(time_livez(
        client.clone(),
        format!("{}/livez", api.url),
        stop.clone(),
    ));
    let readers: Vec<_> = (0..READERS)
        .map(|_| {
            let (client, url, admin, stop) = (
                client.clone(),
                states_url.clone(),
                admin.clone(),
                stop.clone(),
            );
            tokio::spawn(async move {
                for _ in 0_u64.. {
                    let false = stop.load(Ordering::SeqCst) else {
                        break;
                    };
                    snapshot_of_states(&client, &url, &admin).await;
                }
            })
        })
        .collect();
    let (admin_pool, database) = fixture.postgres.clone().expect("PostgreSQL fixture");
    let idle = sample_idle_transactions(
        (*admin_pool.connect_options()).clone(),
        database,
        stop.clone(),
    );
    let publishing = store.clone();
    let published = tokio::spawn(async move { publish_snapshot(&publishing, &second).await })
        .await
        .expect("join the republication")
        .expect("republication");
    let caught_up = states_show(&client, (&states_url, &admin), published.snapshot_id).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    stop.store(true, Ordering::SeqCst);
    let (slowest_livez_ms, livez_answers) = livez.await.expect("livez timing");
    for reader in readers {
        reader.await.expect("node-state reader");
    }
    let (idle_samples, longest_idle_in_transaction_ms) =
        tokio::task::spawn_blocking(move || idle.join().expect("idle sampling"))
            .await
            .expect("join the idle sampler");
    let [decoded_snapshots, built_catalogs, states_bodies] = take_copies();
    drop(feed);
    stop_api(api).await;
    close_test_store(fixture).await;
    Some(RepublishLoad {
        nodes,
        decoded_snapshots,
        built_catalogs,
        states_bodies,
        slowest_livez_ms,
        livez_answers,
        idle_samples,
        longest_idle_in_transaction_ms,
        caught_up,
    })
}

/// A project of `nodes` chained models whose descriptions are hash text, which compresses about as poorly as real documentation; `generation` changes every one.
fn large_snapshot(location: Uuid, nodes: usize, generation: i64) -> SnapshotInput {
    let mut input = orders_snapshot(location, &[]);
    input.generation = generation;
    for index in 0..nodes {
        let name = format!("orders_{index:04}");
        let text = |part: usize| -> String {
            (0..6)
                .map(|piece| sha256_hex(format!("{generation}/{name}/{part}/{piece}").as_bytes()))
                .collect()
        };
        let columns: Vec<Value> = (0..8)
            .map(|column| json!({"name": format!("column_{column}"), "description": text(column + 1)}))
            .collect();
        let deps: Vec<String> = (index > 0)
            .then(|| format!("model:orders_{:04}", index - 1))
            .into_iter()
            .collect();
        input.nodes.insert(
            format!("model:{name}"),
            SnapshotNode {
                kind: "model".into(),
                definition: json!({"name": name, "description": text(0), "columns": columns, "deps": deps,
                    "destination": {"database": null, "schema": "main", "name": name}}),
                raw_sql: None,
                compiled_sql: None,
                python_source: None,
            },
        );
    }
    input
}

/// Whether the node states show `snapshot_id` within three minutes, read every 100 ms as a person watching them.
async fn states_show(
    client: &reqwest::Client,
    (url, session): (&str, &str),
    snapshot_id: Uuid,
) -> bool {
    for _ in 0..1800 {
        let Some(true) = snapshot_of_states(client, url, session)
            .await
            .map(|shown| shown == snapshot_id)
        else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        return true;
    }
    false
}

/// The snapshot the node states are for, read as a person watching them; `None` before they load.
async fn snapshot_of_states(client: &reqwest::Client, url: &str, session: &str) -> Option<Uuid> {
    let response = client
        .get(url)
        .header(header::HOST, "control.example.com")
        .header(header::COOKIE, format!("__Host-sqb-session={session}"))
        .send()
        .await
        .ok()?;
    let states: Value = response.json().await.ok()?;
    states["snapshot_id"].as_str()?.parse().ok()
}

/// `/livez`'s slowest answer in milliseconds and how many answers came, polled every 20 ms until `stop`.
async fn time_livez(client: reqwest::Client, url: String, stop: Arc<AtomicBool>) -> (u64, u64) {
    let (mut slowest, mut answers) = (0_u64, 0_u64);
    for _ in 0_u64.. {
        let false = stop.load(Ordering::SeqCst) else {
            break;
        };
        let started = Instant::now();
        let answered = client
            .get(&url)
            .send()
            .await
            .is_ok_and(|response| response.status().is_success());
        slowest = slowest.max(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX));
        answers += u64::from(answered);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    (slowest, answers)
}

/// Sample every idle-in-transaction session of `database` every `SAMPLE_EVERY` until `stop`, on a thread and connection of its own: the most samples that saw one session idle between the same two statements, and that gap's longest in milliseconds. A server that blocks its own runtime can't stop the sampler, so a stuck transaction keeps being counted, while a paused test process or database server pauses the sampler too and adds at most a sample or two.
fn sample_idle_transactions(
    options: PgConnectOptions,
    database: String,
    stop: Arc<AtomicBool>,
) -> std::thread::JoinHandle<(u64, u64)> {
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("sampler runtime")
            .block_on(async move {
                let pool = PgPoolOptions::new()
                    .max_connections(1)
                    .connect_with(options)
                    .await
                    .expect("sampler connection");
                let mut seen: HashMap<(i32, String), u64> = HashMap::new();
                let (mut samples, mut longest) = (0_u64, 0_f64);
                let mut tick = tokio::time::interval(SAMPLE_EVERY);
                tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
                for _ in 0_u64.. {
                    tick.tick().await;
                    let false = stop.load(Ordering::SeqCst) else {
                        break;
                    };
                    let idle: Vec<(i32, String, f64)> = sqlx_core::query_as::query_as(
                        "SELECT pid, state_change::text, \
                         (EXTRACT(EPOCH FROM (clock_timestamp() - state_change)) * 1000)::float8 \
                         FROM pg_stat_activity WHERE datname=$1 AND state='idle in transaction'",
                    )
                    .bind(&database)
                    .fetch_all(&pool)
                    .await
                    .expect("sample sessions");
                    seen = idle
                        .into_iter()
                        .map(|(pid, since, idle_ms)| {
                            let count = seen.get(&(pid, since.clone())).copied().unwrap_or(0) + 1;
                            (samples, longest) = std::cmp::max_by(
                                (samples, longest),
                                (count, idle_ms),
                                |(a, a_ms), (b, b_ms)| a.cmp(b).then(a_ms.total_cmp(b_ms)),
                            );
                            ((pid, since), count)
                        })
                        .collect();
                }
                pool.close().await;
                (samples, longest as u64)
            })
    })
}
