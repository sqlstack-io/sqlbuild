//! A claimed run, an output store in a temporary folder, a person who may read evidence, and batches.

use crate::runs::models::SqlRunHost;
use std::collections::BTreeMap;
use std::path::Path;

use futures_util::StreamExt;
use object_store::ObjectStore;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::run_output::main::open_output_store::open_output_store;
use crate::run_output::models::OutputSettings;
use crate::run_output::tests::test_types::PageStart;
use crate::runs::models::RunClaim;
use crate::runs::tests::helpers::{queue, request, snapshot};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::run_output::models::{
    OutputBatch, OutputLine, OutputPageQuery, OutputRow, OutputSegment, OutputStore, OutputStream,
};
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_store::store::models::ControlStore;

/// A migrated store's location and a claimed run that selects `orders`.
pub(crate) async fn claimed_run(store: &ControlStore) -> (Uuid, RunClaim) {
    migrate_store(store).await.expect("migrate");
    let location = create_location(store, "orders", "test-admin")
        .await
        .expect("location");
    (location, claimed_run_in(store, (location, 1)).await)
}

/// A claimed run that selects `orders`, of the snapshot `generation` publishes in `location`.
pub(crate) async fn claimed_run_in(
    store: &ControlStore,
    (location, generation): (Uuid, i64),
) -> RunClaim {
    let mut published = snapshot(location);
    published.generation = generation;
    let published = publish_snapshot(store, &published).await.expect("publish");
    queue(
        store,
        &request((location, published.snapshot_id), 61, 0, &["orders"]),
    )
    .await;
    let lease = acquire_lease(store, (Uuid::now_v7(), None))
        .await
        .expect("elect")
        .expect("leader");
    claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
        .await
        .expect("claim")
        .expect("claimable")
}

/// An output store in `folder`, keeping at most `max_bytes_per_run` of a run.
pub(crate) fn output_store(
    store: &ControlStore,
    folder: &Path,
    max_bytes_per_run: Option<u64>,
) -> OutputStore {
    open_output_store(
        &OutputSettings {
            store: Some(format!("file://{}", folder.display())),
            max_bytes_per_run,
        },
        store,
    )
    .expect("output store")
}

/// An administrator who may read every run's evidence, and the audit context they read with.
pub(crate) async fn reader(store: &ControlStore) -> (AuditContext, Uuid) {
    let context = AuditContext {
        actor: "test-operator".into(),
        granting_role: "control-store-owner".into(),
        request_id: Uuid::now_v7(),
        ip_address: None,
    };
    let admin = bootstrap_user(store, &context, "orders-admin")
        .await
        .expect("administrator");
    (context, admin)
}

pub(crate) fn segment(node_key: Option<&str>, stream: OutputStream, text: &str) -> OutputSegment {
    OutputSegment {
        node_key: node_key.map(str::to_owned),
        stream,
        text: text.into(),
        read_at: read_at(0),
        dropped_bytes: 0,
    }
}

/// A read time `millis` milliseconds after a fixed moment.
pub(crate) fn read_at(millis: i64) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::from_timestamp_millis(1_795_000_000_000 + millis).expect("read time")
}

pub(crate) fn batch(number: u64, segments: Vec<OutputSegment>) -> OutputBatch {
    OutputBatch {
        batch: number,
        segments,
    }
}

fn objects(output: &OutputStore) -> object_store::local::LocalFileSystem {
    object_store::local::LocalFileSystem::new_with_prefix(
        output.local_folder().expect("local output"),
    )
    .expect("output folder")
}
/// How many objects the output store holds.
pub(crate) async fn object_count(output: &OutputStore) -> usize {
    objects(output).list(None).count().await
}

/// A stored line as a page returns it, its level read the way the server reads it.
pub(crate) fn line(number: i64, node_key: &str, stream: OutputStream, text: &str) -> OutputLine {
    OutputLine {
        number,
        node_key: node_key.into(),
        stream,
        text: text.into(),
        at: chrono::DateTime::UNIX_EPOCH,
        level: dagnet_server::run_output::models::OutputLevel::of_line(text),
        omitted_before: 0,
    }
}

/// `rows` as JSON with every line's arrival time left out, to compare with lines whose time a test cannot know.
pub(crate) fn timeless(rows: &[OutputRow]) -> serde_json::Value {
    let mut value: serde_json::Value = serde_json::to_value(rows).expect("rows");
    for row in value.as_array_mut().expect("rows") {
        row["line"]["at"] = serde_json::Value::Null;
        row["sample"]["at"] = serde_json::Value::Null;
    }
    value
}

/// A page row of one line.
pub(crate) fn line_row(number: i64, node_key: &str, stream: OutputStream, text: &str) -> OutputRow {
    OutputRow::Line {
        line: line(number, node_key, stream, text),
    }
}

/// A page row folding `count` similar lines from `sample`'s.
pub(crate) fn similar_row(count: i64, sample: OutputLine) -> OutputRow {
    OutputRow::Similar {
        from: sample.number,
        count,
        sample,
    }
}

/// A page query for one node's view, or the run's, from `start`.
pub(crate) fn page_query(
    (node, stream): (Option<&str>, Option<OutputStream>),
    start: PageStart,
    (limit, collapse, around): (u32, bool, Option<i64>),
) -> OutputPageQuery {
    OutputPageQuery {
        node: node.map(str::to_owned),
        stream,
        from: start.from,
        before: start.before,
        tail: start.tail,
        limit: Some(limit),
        collapse,
        around,
    }
}

/// Make the folder holding the run's chunks read-only, or writable again, so deleting them fails or works.
#[cfg(unix)]
pub(crate) async fn set_chunks_writable(output: &OutputStore, folder: &Path, writable: bool) {
    use std::os::unix::fs::PermissionsExt;
    let first = objects(output)
        .list(None)
        .next()
        .await
        .expect("a stored chunk")
        .expect("listed");
    let chunks = folder.join(first.location.as_ref()).with_file_name("");
    let mode: u32 = [0o555, 0o755][usize::from(writable)];
    std::fs::set_permissions(&chunks, std::fs::Permissions::from_mode(mode)).expect("permissions");
}

/// A case's path, with a leading `/` read as this platform's root, the temporary folder's, so it is absolute there too.
pub(crate) fn platform_path(path: &str) -> std::path::PathBuf {
    let temporary: std::path::PathBuf = std::env::temp_dir();
    let root: &std::path::Path = temporary.ancestors().last().expect("a filesystem root");
    path.strip_prefix('/')
        .map_or_else(|| std::path::PathBuf::from(path), |rest| root.join(rest))
}

impl crate::run_output::types::NodeLogReport
    for crate::run_output::tests::test_types::RecordingReport
{
    fn report(&self, key: &str, change: &crate::runs::models::RunChange) -> Result<(), String> {
        std::thread::sleep(std::time::Duration::from_millis(1));
        self.reported
            .lock()
            .expect("reported lines")
            .push((key.to_owned(), change.clone()));
        drop(self.arrivals.lock().expect("arrivals").send(key.to_owned()));
        self.acknowledged
            .then_some(())
            .ok_or_else(|| "the fake server refused the line".to_owned())
    }
}

/// The node sends its own waiting lines, as it does when it finishes.
pub(crate) fn flush_node(sender: &crate::run_output::models::NodeLogSender, node: &str) {
    sender.flush(node);
}

/// The run closes the sender, which sends what is waiting.
pub(crate) fn close_sender(sender: &crate::run_output::models::NodeLogSender, _node: &str) {
    sender.close();
}

/// The statements storing one batch takes: `segments` stdout segments, two to each node, each a line then `error_lines` error lines, and one error line on the first node's stderr after its first segment. Then the first node's segments' first node lines, its marked lines' count, first and last node lines, and its stdout lines and marks.
pub(crate) async fn batch_statements(
    store: &ControlStore,
    output: &OutputStore,
    (segments, error_lines): (usize, usize),
) -> (usize, (Vec<i64>, (usize, i64, i64), (i64, i64))) {
    let (_, claim) = claimed_run(store).await;
    let run_id = claim.request.run_id;
    let text = format!(
        "loaded rows\n{}",
        "error: one row was rejected\n".repeat(error_lines)
    );
    let mut parts: Vec<OutputSegment> = (0..segments)
        .map(|index| {
            let node = format!("model:node_{:03}", index % (segments / 2));
            segment(Some(&node), OutputStream::Stdout, &text)
        })
        .collect();
    parts.insert(
        1,
        segment(
            Some("model:node_000"),
            OutputStream::Stderr,
            "error: one row was rejected\n",
        ),
    );
    let (stored, statements) = dagnet_store::store::testing::STATEMENTS
        .scope(std::cell::Cell::new(0), async {
            let stored =
                dagnet_server::run_output::main::publish_output_batch::publish_output_batch::<
                    crate::api::models::ServerFacts,
                >(store, output, (run_id, claim.claim_id), batch(0, parts))
                .await;
            (
                stored,
                dagnet_store::store::testing::STATEMENTS.with(std::cell::Cell::get),
            )
        })
        .await;
    stored.expect("batch");
    let read = |sql: &'static str| async move {
        let transaction = dagnet_store::store::main::begin::begin(
            store,
            dagnet_store::store::models::TransactionMode::Read,
        )
        .await
        .expect("begin");
        let (transaction, rows) = dagnet_store::store::main::query::query(
            transaction,
            sql,
            vec![dagnet_store::store::models::Parameter::Id(run_id)],
        )
        .await
        .expect("read");
        dagnet_store::store::main::commit::commit(transaction)
            .await
            .expect("commit");
        rows
    };
    let numbers = |rows: Vec<dagnet_store::store::types::Row>, column: &str| -> Vec<i64> {
        rows.iter().filter_map(|row| row[column].as_i64()).collect()
    };
    let lines = numbers(
        read("SELECT node_line FROM sqb_run_output_segments WHERE run_id=$1 AND node_key='model:node_000' ORDER BY run_line").await,
        "node_line",
    );
    let marks = numbers(
        read("SELECT node_line FROM sqb_run_output_marks WHERE run_id=$1 AND node_key='model:node_000' ORDER BY node_line").await,
        "node_line",
    );
    let marks = (
        marks.len(),
        marks.first().copied().unwrap_or_default(),
        marks.last().copied().unwrap_or_default(),
    );
    let totals = read("SELECT line_count, mark_count FROM sqb_run_output_streams WHERE run_id=$1 AND node_key='model:node_000' AND stream='stdout'").await;
    let totals = totals
        .first()
        .map(|row| {
            (
                row["line_count"].as_i64().unwrap_or_default(),
                row["mark_count"].as_i64().unwrap_or_default(),
            )
        })
        .unwrap_or_default();
    (statements, (lines, marks, totals))
}
