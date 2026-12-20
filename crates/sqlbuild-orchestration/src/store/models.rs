//! Native database handles and bound values shared by control-plane operations.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlbuild_recall::records::models::{RecallRow, RowEnvelope};
use sqlbuild_recall::schema::models::ColumnType;
use sqlbuild_recall::store::models::ConflictEvidence;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::store::_helpers::postgres_pool::{dedicated_session, open_dedicated_session};
use crate::store::_helpers::recall_rows::{
    append_events, append_invocations_events, append_worker_records,
};
use crate::store::_helpers::writer_hold::{record_abandoned_postgres, record_abandoned_sqlite};
use crate::store::constants::JSON_STATEMENT_BYTES;
use crate::store::errors::ControlError;

/// An installation's control store. Workers and locations never receive this handle.
#[derive(Clone, Debug)]
pub enum ControlStore {
    Sqlite(SqliteStore),
    Postgres(sqlx_postgres::PgPool),
}

/// A scheduler step whose writes need the lease, and the run it changes when it changes one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeaseStep {
    /// What the step does, as a phrase after "while", such as "advancing a job group run".
    pub name: &'static str,
    pub run_id: Option<Uuid>,
}

impl std::fmt::Display for LeaseStep {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.run_id {
            Some(run_id) => write!(formatter, "{} {run_id}", self.name),
            None => formatter.write_str(self.name),
        }
    }
}

/// A PostgreSQL session of this process's own for one purpose, outside the pool and the writer gate: it opens on first use with the pool's options, holds each statement and lock wait to `limit`, and is replaced after a statement on it fails or goes unanswered past `limit` and the answer margin.
#[derive(Clone, Debug)]
pub(crate) struct DedicatedSession {
    pub(crate) pool: sqlx_postgres::PgPool,
    pub(crate) limit: std::time::Duration,
    pub(crate) session: Arc<tokio::sync::Mutex<Option<sqlx_postgres::PgConnection>>>,
}

impl DedicatedSession {
    /// `statement` run on the session once no other caller uses it.
    pub(crate) async fn run<T>(
        &self,
        statement: impl for<'c> FnOnce(
            &'c mut sqlx_postgres::PgConnection,
        ) -> futures_util::future::BoxFuture<
            'c,
            Result<T, sqlx_core::Error>,
        >,
    ) -> Result<T, ControlError> {
        let mut session = self.session.lock().await;
        let deadline = self.limit + crate::store::constants::ANSWER_MARGIN;
        let connection = match session.as_mut() {
            Some(connection) => connection,
            None => session.insert(
                crate::store::_helpers::postgres_pool::within(
                    deadline,
                    open_dedicated_session(&self.pool, self.limit),
                )
                .await?,
            ),
        };
        let result =
            crate::store::_helpers::postgres_pool::within(deadline, statement(connection)).await;
        if result.is_err() {
            *session = None;
        }
        result
    }
}

/// The connections a server's PostgreSQL pool may open, and whether its installation set them in `server.toml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlPool {
    pub connections: u32,
    pub configured: bool,
}

impl ControlPool {
    /// The size `configured` in `server.toml`, or else 10 connections plus 2 for each of the `workers` the server's launchers may run at once.
    #[must_use]
    pub fn for_server(configured: Option<std::num::NonZeroU32>, workers: usize) -> Self {
        match configured {
            Some(connections) => Self {
                connections: connections.get(),
                configured: true,
            },
            None => Self {
                connections: crate::store::constants::POOL_CONNECTIONS.saturating_add(
                    crate::store::constants::POOL_CONNECTIONS_PER_WORKER
                        .saturating_mul(u32::try_from(workers).unwrap_or(u32::MAX)),
                ),
                configured: false,
            },
        }
    }
}

/// A SQLite store's file, and an idle connection that keeps its WAL index between transactions.
#[derive(Clone, Debug)]
pub struct SqliteStore {
    pub(crate) path: PathBuf,
    pub(crate) _keeper: Arc<Mutex<rusqlite::Connection>>,
}

impl std::ops::Deref for SqliteStore {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for SqliteStore {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

/// The first copy wins; duplicate events retain their original storage cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecallAppendOutcome {
    pub inserted: bool,
    pub storage_id: Option<i64>,
    pub conflict: Option<ConflictEvidence>,
}

/// A control-plane fact shares Recall's durable sequencing and conflict handling.
#[derive(Debug)]
pub(crate) struct ControlEvent<'a> {
    pub(crate) event_id: Uuid,
    pub(crate) invocation_id: String,
    pub(crate) event_type: &'a str,
    pub(crate) producer: &'static str,
    pub(crate) occurred_at: DateTime<Utc>,
    pub(crate) run_id: Option<Uuid>,
    pub(crate) payload: serde_json::Value,
}

/// A row whose location and target decide whether a person's target-scoped read may name it.
#[derive(Clone, Copy, Debug)]
pub(crate) enum TargetRow {
    Run(Uuid),
    Trigger(Uuid),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TransactionMode {
    Read,
    Write,
    /// A write with SQLite foreign keys off, so a migration can rebuild a referenced table; it checks them before commit.
    Migrate,
    /// A write that may run long, as publishing a large snapshot does: PostgreSQL holds it to the long statement and idle limits.
    Publish,
}

/// An owned transaction; abandoning it rolls back, including when an async task is cancelled.
#[derive(Debug)]
pub(crate) struct ControlTransaction {
    pub(crate) connection: Option<Connection>,
    /// The store it began on, for reads that run in their own short transactions, such as a whole snapshot's nodes.
    pub(crate) store: ControlStore,
    pub(crate) now: DateTime<Utc>,
    /// How it began: a read transaction never writes, and takes no turn on the writer gate.
    pub(crate) mode: TransactionMode,
    pub(crate) changes: BTreeSet<Change>,
    pub(crate) notifications: Option<broadcast::Sender<ChangeMessage>>,
    /// The longest writer hold it saw as it began: its own wait for the lock, or this process's current SQLite writer's turn.
    pub(crate) seen_hold: std::time::Duration,
}

/// Test-only counts of writer turns: `now` for the turn running, `most` for the costliest so far, each as statements and SQLite VM steps.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WriterTurnCount {
    pub(crate) now: (usize, u64),
    pub(crate) most: (usize, u64),
}

/// This process's turn to write one control store, and the holder its gate reports until it drops.
#[derive(Debug)]
pub(crate) struct WriterTurn {
    pub(crate) _turn: tokio::sync::OwnedMutexGuard<()>,
    pub(crate) holder: std::sync::Arc<WriterHolder>,
}

/// What holds the writer gate, when it took the database lock, and the work done under that lock.
#[derive(Debug)]
pub(crate) struct WriterHolder {
    /// The API route the writer serves, or `background work`.
    pub(crate) operation: String,
    pub(crate) taken: std::time::Instant,
    /// Set once the writer has the database's writer lock, which another process may hold while this one has the turn.
    pub(crate) locked: std::sync::OnceLock<std::time::Instant>,
    pub(crate) statements: std::sync::atomic::AtomicU64,
    pub(crate) step: std::sync::OnceLock<LeaseStep>,
    pub(crate) group: std::sync::OnceLock<Uuid>,
    pub(crate) principal: std::sync::OnceLock<Uuid>,
    pub(crate) activity: Arc<WriterActivity>,
}

impl WriterHolder {
    pub(crate) fn operation_name(&self) -> &str {
        self.step.get().map_or(&self.operation, |step| step.name)
    }

    pub(crate) fn over_budget(held: std::time::Duration, statements: u64) -> bool {
        held > crate::store::constants::WRITER_HOLD_BUDGET
            || statements > crate::store::constants::WRITER_STATEMENT_BUDGET
    }

    /// Stop between statements or before commit, while dropping the transaction can still roll it back.
    pub(crate) fn check_budget(&self) -> Result<(), ControlError> {
        let Some(locked) = self.locked.get() else {
            return Ok(());
        };
        let statements = self.statements.load(std::sync::atomic::Ordering::Relaxed);
        if Self::over_budget(locked.elapsed(), statements)
            && (cfg!(test) || std::env::var("SQLBUILD_WRITER_CUTOFF").as_deref() == Ok("1"))
        {
            #[cfg(test)]
            crate::store::_helpers::statement_count::note_hold_cpu();
            if statements > crate::store::constants::WRITER_STATEMENT_BUDGET {
                return Err(ControlError::WriterStatementBudgetExceeded(
                    self.operation_name().to_owned(),
                ));
            }
            return Err(ControlError::WriterBudgetExceeded(
                self.operation_name().to_owned(),
            ));
        }
        Ok(())
    }
}

impl Drop for WriterHolder {
    fn drop(&mut self) {
        let Some(held) = self.locked.get().map(std::time::Instant::elapsed) else {
            return;
        };
        let statements = self.statements.load(std::sync::atomic::Ordering::Relaxed);
        let over = Self::over_budget(held, statements);
        if over {
            crate::health::_helpers::writer_summary::log_long_writer_hold(self, held, statements);
        }
        self.activity
            .budget
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .record(Utc::now(), held, self.operation_name(), over);
        self.activity.record(WriterSample {
            at: std::time::Instant::now(),
            operation: std::mem::take(&mut self.operation),
            took: held,
            queued: None,
        });
    }
}

/// One writer waiting for a store's turn: counted among the writers waiting until it stops, by taking its turn, giving up, or being dropped with the request it serves, and then kept as a wait.
#[derive(Debug)]
pub(crate) struct WriterWait {
    activity: Arc<WriterActivity>,
    operation: String,
    asked: std::time::Instant,
    queued: u64,
}

impl WriterWait {
    /// `operation` joining the writers waiting on `activity`'s store.
    pub(crate) fn join(activity: Arc<WriterActivity>, operation: String) -> WriterWait {
        let queued: u64 = activity
            .waiting
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;
        WriterWait {
            activity,
            operation,
            asked: std::time::Instant::now(),
            queued,
        }
    }
}

impl Drop for WriterWait {
    fn drop(&mut self) {
        self.activity
            .waiting
            .fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        self.activity.record(WriterSample {
            at: std::time::Instant::now(),
            operation: std::mem::take(&mut self.operation),
            took: self.asked.elapsed(),
            queued: Some(self.queued),
        });
    }
}

/// One store's writer turns in this process over the last `WRITER_ACTIVITY_WINDOW`: how many writers wait for a turn now, and each recent wait and lock hold, at most `WRITER_ACTIVITY_SAMPLES` of them.
#[derive(Debug, Default)]
pub(crate) struct WriterActivity {
    pub(crate) waiting: std::sync::atomic::AtomicU64,
    samples: Mutex<std::collections::VecDeque<WriterSample>>,
    pub(crate) budget: Mutex<WriterBudget>,
}

/// Only holds that can still become the longest as earlier ones age out, plus today's count.
#[derive(Debug, Default)]
pub(crate) struct WriterBudget {
    longest: std::collections::VecDeque<(DateTime<Utc>, std::time::Duration, String)>,
    today: Option<chrono::NaiveDate>,
    over: u64,
}

impl WriterBudget {
    fn expire(&mut self, now: DateTime<Utc>) {
        if self.today != Some(now.date_naive()) {
            self.today = Some(now.date_naive());
            self.over = 0;
        }
        while self
            .longest
            .front()
            .is_some_and(|(at, _, _)| now - *at >= chrono::TimeDelta::hours(1))
        {
            self.longest.pop_front();
        }
    }

    pub(crate) fn record(
        &mut self,
        now: DateTime<Utc>,
        held: std::time::Duration,
        operation: &str,
        over: bool,
    ) {
        self.expire(now);
        self.over += u64::from(over);
        while self
            .longest
            .back()
            .is_some_and(|(_, duration, _)| *duration <= held)
        {
            self.longest.pop_back();
        }
        self.longest.push_back((now, held, operation.to_owned()));
    }

    pub(crate) fn summary(
        &mut self,
        now: DateTime<Utc>,
    ) -> (u64, Option<(DateTime<Utc>, std::time::Duration, String)>) {
        self.expire(now);
        (self.over, self.longest.front().cloned())
    }
}

/// One writer's wait for its turn, with how many writers were waiting once it joined them, or one writer's hold of the writer lock.
#[derive(Clone, Debug)]
pub(crate) struct WriterSample {
    pub(crate) at: std::time::Instant,
    /// The API route the writer serves, or `background work`.
    pub(crate) operation: String,
    pub(crate) took: std::time::Duration,
    /// `Some` for a wait: the writers waiting once it joined them, itself included; `None` for a hold.
    pub(crate) queued: Option<u64>,
}

impl WriterActivity {
    /// The writer turns over the last minute of every store this process writes.
    pub(crate) fn of_every_store() -> Vec<Arc<WriterActivity>> {
        crate::store::_helpers::writer_gate::writer_activities()
    }

    /// Keep `sample`, dropping those past the window, and the oldest past the sample bound.
    pub(crate) fn record(&self, sample: WriterSample) {
        let mut samples = self
            .samples
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let window = crate::store::constants::WRITER_ACTIVITY_WINDOW;
        while samples
            .front()
            .is_some_and(|oldest| oldest.at.elapsed() > window)
            || samples.len() >= crate::store::constants::WRITER_ACTIVITY_SAMPLES
        {
            samples.pop_front();
        }
        samples.push_back(sample);
    }

    /// The waits and holds within the window, oldest first.
    pub(crate) fn recent(&self) -> Vec<WriterSample> {
        let window = crate::store::constants::WRITER_ACTIVITY_WINDOW;
        self.samples
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .filter(|sample| sample.at.elapsed() <= window)
            .cloned()
            .collect()
    }
}

#[derive(Debug)]
pub(crate) enum Connection {
    Sqlite(SqliteSession),
    Postgres(PostgresSession),
}

/// When a writing transaction took the store's writer lock, on the database clock and on this process's.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WriterHold {
    pub(crate) now: DateTime<Utc>,
    pub(crate) taken: std::time::Instant,
}

/// A SQLite transaction's connection and, for a writer, its turn on this process's gate; dropped uncommitted after a long hold, it records the hold's end before the turn ends.
#[derive(Debug)]
pub(crate) struct SqliteSession {
    pub(crate) connection: rusqlite::Connection,
    /// Set while a writer may still commit or abandon its hold.
    pub(crate) hold: Option<WriterHold>,
    pub(crate) turn: Option<WriterTurn>,
}

/// A PostgreSQL transaction; dropped uncommitted after a long hold, it records the hold's end before the lock is let go.
#[derive(Debug)]
pub(crate) struct PostgresSession {
    /// `None` only once it has finished.
    pub(crate) transaction:
        Option<sqlx_core::transaction::Transaction<'static, sqlx_postgres::Postgres>>,
    /// Set while a writer may still commit or abandon its hold.
    pub(crate) hold: Option<WriterHold>,
    /// A writer's turn on this process's gate, held until the transaction ends.
    pub(crate) turn: Option<WriterTurn>,
}

impl std::ops::Deref for SqliteSession {
    type Target = rusqlite::Connection;

    fn deref(&self) -> &rusqlite::Connection {
        &self.connection
    }
}

impl Drop for SqliteSession {
    fn drop(&mut self) {
        record_abandoned_sqlite(&self.connection, self.hold.take());
    }
}

impl PostgresSession {
    /// The open transaction.
    pub(crate) fn transaction(
        &mut self,
    ) -> Result<
        &mut sqlx_core::transaction::Transaction<'static, sqlx_postgres::Postgres>,
        ControlError,
    > {
        self.transaction
            .as_mut()
            .ok_or_else(|| ControlError::Invalid("transaction has already finished".into()))
    }
}

impl Drop for PostgresSession {
    fn drop(&mut self) {
        record_abandoned_postgres(self.hold.take(), self.transaction.take(), self.turn.take());
    }
}

impl Connection {
    /// The writer hold this transaction has not yet committed or abandoned.
    pub(crate) fn hold(&self) -> Option<WriterHold> {
        match self {
            Connection::Sqlite(session) => session.hold,
            Connection::Postgres(session) => session.hold,
        }
    }

    /// A writer's turn on this process's gate.
    pub(crate) fn turn(&self) -> Option<&WriterTurn> {
        match self {
            Connection::Sqlite(session) => session.turn.as_ref(),
            Connection::Postgres(session) => session.turn.as_ref(),
        }
    }
}

impl ControlStore {
    /// Retry only a rejected login after the URL file rotates, never a write with an uncertain outcome.
    pub(crate) async fn after_rotation<T, F: Future<Output = Result<T, ControlError>>>(
        pool: &sqlx_postgres::PgPool,
        request: impl Fn() -> F,
    ) -> Result<T, ControlError> {
        use crate::store::_helpers::postgres_pool::{login_rejected, refreshed_url};
        let rejected = pool.connect_options();
        match request().await {
            Err(error) if login_rejected(&error) && refreshed_url(pool, &rejected).await => {
                request().await
            }
            result => result,
        }
    }

    pub(crate) fn write_deadline() -> std::time::Duration {
        crate::store::_helpers::postgres_pool::answer_deadline(TransactionMode::Write)
    }

    /// On PostgreSQL, this process's session for `purpose` outside the pool and the writer gate, its statements held to `limit`; a SQLite store has one writer, so it has none.
    pub(crate) fn dedicated_session(
        &self,
        purpose: &'static str,
        limit: std::time::Duration,
    ) -> Option<DedicatedSession> {
        match self {
            Self::Postgres(pool) => Some(dedicated_session(pool, (purpose, limit))),
            Self::Sqlite(_) => None,
        }
    }

    /// The control database URL in the file at `path`, such as a mounted secret, without one trailing newline; an unreadable or empty file is an error naming the file, never its contents.
    pub fn read_url_file(path: &Path) -> Result<String, ControlError> {
        crate::store::_helpers::postgres_pool::read_url_file(path)
    }

    /// When the database rejects this store's login, read `path` again and connect with the URL it holds if that changed; `url` is the one read there at start. A SQLite store has no login to reject.
    pub fn follow_url_file(&self, (path, url): (&Path, &str)) {
        if let Self::Postgres(pool) = self {
            crate::store::_helpers::postgres_pool::watch(pool, (path, url));
        }
    }

    /// `request`'s result, or an unreachable-database error once the database hasn't answered it within `limit`.
    pub(crate) fn answered_within<T, E: Into<ControlError>>(
        limit: std::time::Duration,
        request: impl Future<Output = Result<T, E>>,
    ) -> impl Future<Output = Result<T, ControlError>> {
        crate::store::_helpers::postgres_pool::within(limit, request)
    }

    /// The operation in this process holding the store's writer lock, and for how long; `None` while no writer here has it.
    pub(crate) fn writer_holder(
        &self,
    ) -> Result<Option<(String, std::time::Duration)>, ControlError> {
        crate::store::_helpers::writer_gate::current_writer(self)
    }

    /// This process's writer turns on this store over the last minute; `None` before its first write.
    pub(crate) fn writer_activity(&self) -> Result<Option<Arc<WriterActivity>>, ControlError> {
        crate::store::_helpers::writer_gate::writer_activity(self)
    }

    /// A PostgreSQL store's host, port, database and options (such as its schema), or a SQLite store's file.
    pub(crate) fn identity(&self) -> String {
        match self {
            ControlStore::Postgres(pool) => {
                let options = pool.connect_options();
                format!(
                    "{}:{}/{}?{}",
                    options.get_host(),
                    options.get_port(),
                    options.get_database().unwrap_or_default(),
                    options.get_options().unwrap_or_default()
                )
            }
            ControlStore::Sqlite(sqlite) => sqlite.path.display().to_string(),
        }
    }
}

impl ControlTransaction {
    pub(crate) fn writer(&self) -> Option<&WriterHolder> {
        if self.mode == TransactionMode::Migrate {
            return None;
        }
        self.connection
            .as_ref()?
            .turn()
            .map(|turn| turn.holder.as_ref())
    }

    /// Append many new facts of one invocation in a fixed number of statements, however many there are: each event's storage ID, in the order given. Every event belongs to `invocation_id` and is new: one the store already holds is an error, since a retried fact is appended one at a time with its conflict evidence.
    pub(crate) async fn append_control_events(
        self,
        (invocation_id, events): (&str, Vec<ControlEvent<'_>>),
    ) -> Result<(Self, Vec<i64>), ControlError> {
        append_events(self, (invocation_id, events)).await
    }

    /// New events of any number of invocations, in statements that do not grow with their number; each event's outcome, in order, as `append_control_event` would give it.
    pub(crate) async fn append_control_events_of_runs(
        self,
        events: Vec<ControlEvent<'_>>,
    ) -> Result<(Self, Vec<RecallAppendOutcome>), ControlError> {
        append_invocations_events(self, events).await
    }

    /// Store the active worker's batch and return one outcome per input, in delivery order.
    pub(crate) async fn append_worker_records(
        self,
        envelope: &RowEnvelope,
        rows: &[RecallRow],
    ) -> Result<(Self, Vec<RecallAppendOutcome>), ControlError> {
        append_worker_records(self, envelope, rows).await
    }

    /// Whether the store is PostgreSQL, for the few reads written differently there.
    pub(crate) fn is_postgres(&self) -> bool {
        matches!(self.connection, Some(Connection::Postgres(_)))
    }

    /// `column`, a compressed body, selected as hexadecimal text, never as bytes, which the store returns one JSON number per byte.
    pub(crate) fn hex_column(&self, column: &str) -> String {
        if self.is_postgres() {
            format!("encode({column}, 'hex')")
        } else {
            format!("hex({column})")
        }
    }

    /// `expression`, hexadecimal text such as a JSON field, as the bytes it spells, to store as a body.
    pub(crate) fn unhex_value(&self, expression: &str) -> String {
        if self.is_postgres() {
            format!("decode({expression}, 'hex')")
        } else {
            format!("unhex({expression})")
        }
    }

    /// `rows` in order, split so each part's JSON array, with its brackets and commas, is at most `JSON_STATEMENT_BYTES`; a larger row goes alone.
    pub(crate) fn json_chunks(rows: Vec<Value>) -> Vec<Vec<Value>> {
        let mut chunks: Vec<Vec<Value>> = Vec::new();
        let mut bytes = 1;
        for row in rows {
            let size = row.to_string().len() + 1;
            if chunks.is_empty() || bytes + size > JSON_STATEMENT_BYTES {
                chunks.push(Vec::new());
                bytes = 1;
            }
            bytes += size;
            if let Some(chunk) = chunks.last_mut() {
                chunk.push(row);
            }
        }
        chunks
    }

    /// `bytes` as lowercase hexadecimal text, which `unhex_value` reads back as bytes.
    fn hex_text(bytes: &[u8]) -> String {
        bytes
            .iter()
            .fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
                let _ = write!(text, "{byte:02x}");
                text
            })
    }

    /// Each hash's body as a `{"hash", "body"}` row with the body in hexadecimal, serialized in JSON arrays of at most `JSON_STATEMENT_BYTES`, one per `insert_bodies` statement. The work grows with the bodies, so a publication runs it off the async workers before its writer turn opens and no transaction sits idle while it runs.
    pub(crate) fn body_rows(bodies: BTreeMap<String, Vec<u8>>) -> Vec<String> {
        let rows: Vec<Value> = bodies
            .into_iter()
            .map(|(hash, body)| serde_json::json!({"hash": hash, "body": Self::hex_text(&body)}))
            .collect();
        Self::json_chunks(rows)
            .into_iter()
            .map(|chunk| Value::Array(chunk).to_string())
            .collect()
    }

    /// The rows of the JSON array `parameter` as a table `j` of `columns`, each with the PostgreSQL type it binds as; fields come from `json_cell`.
    pub(crate) fn json_rows(&self, parameter: &str, columns: &[(&str, &str)]) -> String {
        if self.is_postgres() {
            let typed: Vec<String> = columns
                .iter()
                .map(|(column, kind)| format!("{column} {kind}"))
                .collect();
            format!(
                "jsonb_to_recordset(CAST({parameter} AS JSONB)) AS j({})",
                typed.join(", ")
            )
        } else {
            let extracted: Vec<String> = columns
                .iter()
                .map(|(column, _)| format!("json_extract(value, '$.{column}') AS {column}"))
                .collect();
            format!(
                "(SELECT {} FROM json_each({parameter})) AS j",
                extracted.join(", ")
            )
        }
    }

    /// `parameter` as a field `json_rows` reads back as the value the parameter binds as: a time as the text SQLite stores, a JSON document as its own text on SQLite, as `Parameter::Json` stores it, and bytes as hexadecimal text to pass through `unhex_value`.
    pub(crate) fn json_cell(&self, parameter: Parameter) -> Value {
        match parameter {
            Parameter::Null(_)
            | Parameter::OptionalText(None)
            | Parameter::OptionalId(None)
            | Parameter::OptionalTime(None) => Value::Null,
            Parameter::Text(text) | Parameter::OptionalText(Some(text)) => Value::String(text),
            Parameter::Bytes(bytes) => Value::String(Self::hex_text(&bytes)),
            Parameter::Integer(value) => Value::from(value),
            Parameter::Real(value) => Value::from(value),
            Parameter::Boolean(value) => Value::Bool(value),
            Parameter::Json(value) if self.is_postgres() => value,
            Parameter::Json(value) => Value::String(value.to_string()),
            Parameter::Id(id) | Parameter::OptionalId(Some(id)) => Value::String(id.to_string()),
            Parameter::Time(time) | Parameter::OptionalTime(Some(time)) => {
                Value::String(time.to_rfc3339_opts(chrono::SecondsFormat::Micros, true))
            }
        }
    }

    /// `column`, text to order by its bytes as SQLite does, never by the database's collation, which under a locale such as en_US ignores case and punctuation.
    pub(crate) fn byte_order(&self, column: &str) -> String {
        if self.is_postgres() {
            format!("{column} COLLATE \"C\"")
        } else {
            column.to_owned()
        }
    }
}

/// Transaction-local invalidations, not another durable lifecycle or event log.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Change {
    /// The run itself changed: queued, claimed, started, ended, cancelled, retried or acknowledged.
    Run(Uuid),
    /// Work inside the run moved on, such as a node finishing; run listings never hear of it.
    RunProgress(Uuid),
    Trigger(Uuid),
    Snapshot(Uuid, String),
    NodeStatus(Uuid, String),
    /// A condition was acknowledged or withdrawn; the Overview reloads on the runs topic.
    Attention(Uuid, String),
    /// A location target checked in or reported health other than a warehouse sync, such as a load or connection check.
    LocationHealth(Uuid, String),
    /// A location target reported how its warehouse sync is going.
    WarehouseSync(Uuid, String),
    /// Work was queued for a location target, such as a person's plan.
    LocationWork(Uuid, String),
    Credentials,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ChangeTopic {
    Runs,
    Run(Uuid),
    Ticks,
    Snapshot,
    NodeStatus,
    /// Only people's feeds carry it, so the pages they watch reload; a location knows its own health.
    LocationHealth,
    /// Only people's feeds carry it, like `LocationHealth`.
    WarehouseSync,
    /// Only locations' feeds carry it, so a location claims new work without waiting for its next poll.
    LocationWork,
}

/// Fixed-size routing payloads fit PostgreSQL NOTIFY even with long target labels.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ChangeMessage {
    Changed {
        location_id: Uuid,
        target_hash: String,
        topic: ChangeTopic,
    },
    CredentialsChanged,
    Resync,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ChangedScope {
    pub(crate) location_id: Uuid,
    pub(crate) target: String,
}

/// Parameters keep their PostgreSQL types; SQLite uses their corresponding storage classes.
#[derive(Clone, Debug)]
pub(crate) enum Parameter {
    Null(ColumnType),
    Text(String),
    OptionalText(Option<String>),
    Bytes(Vec<u8>),
    Integer(i64),
    Real(f64),
    Json(serde_json::Value),
    Boolean(bool),
    Id(Uuid),
    OptionalId(Option<Uuid>),
    Time(DateTime<Utc>),
    OptionalTime(Option<DateTime<Utc>>),
}

impl Parameter {
    /// The PostgreSQL type `json_rows` reads this parameter's `json_cell` as; bytes are hexadecimal text.
    pub(crate) fn postgres_type(&self) -> &'static str {
        match self {
            Self::Text(_)
            | Self::OptionalText(_)
            | Self::Bytes(_)
            | Self::Null(ColumnType::Text | ColumnType::Blob) => "TEXT",
            Self::Integer(_) | Self::Null(ColumnType::Integer) => "BIGINT",
            Self::Real(_) | Self::Null(ColumnType::Real) => "DOUBLE PRECISION",
            Self::Json(_) | Self::Null(ColumnType::Json) => "JSONB",
            Self::Boolean(_) | Self::Null(ColumnType::Boolean) => "BOOLEAN",
            Self::Id(_) | Self::OptionalId(_) => "UUID",
            Self::Time(_) | Self::OptionalTime(_) | Self::Null(ColumnType::Timestamp) => {
                "TIMESTAMPTZ"
            }
        }
    }

    /// Numbered placeholders for the parameters at these positions, such as an IN list.
    pub(crate) fn placeholders(positions: std::ops::RangeInclusive<usize>) -> String {
        positions
            .map(|index| format!("${index}"))
            .collect::<Vec<_>>()
            .join(",")
    }
}
