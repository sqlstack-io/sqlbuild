//! Native database handles and bound values shared by control-plane operations.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use serde_json::Value;
use uuid::Uuid;

use crate::store::_helpers::postgres_pool::{dedicated_session, open_dedicated_session};
use crate::store::_helpers::writer_hold::{record_abandoned_postgres, record_abandoned_sqlite};
use crate::store::constants::JSON_STATEMENT_BYTES;
use crate::store::errors::ControlError;
use crate::store::types::{AfterCommit, LogLine, LogLongHold, ResolveChanges, StopOverBudget};

/// An installation's control store. Workers and locations never receive this handle.
#[derive(Clone, Debug)]
pub enum ControlStore {
    Sqlite(SqliteStore),
    Postgres(PostgresStore),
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

/// What people read when a snapshot no longer decodes, in the host's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnreadableWording {
    /// For a run that reads the snapshot.
    pub run: &'static str,
    /// For any other request that reads it, such as a job page.
    pub request: &'static str,
}

/// A PostgreSQL session of this process's own for one purpose, outside the pool and the writer gate: it opens on first use with the pool's options, holds each statement and lock wait to `limit`, and is replaced after a statement on it fails or goes unanswered past `limit` and the answer margin.
#[derive(Clone, Debug)]
pub struct DedicatedSession {
    pub pool: sqlx_postgres::PgPool,
    pub limit: std::time::Duration,
    pub session: Arc<tokio::sync::Mutex<Option<sqlx_postgres::PgConnection>>>,
}

impl DedicatedSession {
    /// `statement` run on the session once no other caller uses it.
    pub async fn run<T>(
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

/// A SQLite store's file, and an idle connection that keeps its WAL index between transactions.
#[derive(Clone, Debug)]
pub struct SqliteStore {
    pub path: PathBuf,
    pub _keeper: Arc<Mutex<rusqlite::Connection>>,
    pub host: StoreHost,
}

/// A PostgreSQL store's pool, and its host's hooks.
#[derive(Clone, Debug)]
pub struct PostgresStore {
    pub pool: sqlx_postgres::PgPool,
    pub host: StoreHost,
}

/// What the host that opened a store installs on it: its table prefix and writer lock, the resolution of each transaction's changes at commit, the log line for a writer hold over budget, whether such a writer stops, and how it writes its server log.
#[derive(Clone, Copy, Debug)]
pub struct StoreHost {
    /// What every table and index name starts with, in place of `{prefix}` in the host's statements.
    pub prefix: &'static str,
    /// The PostgreSQL advisory lock every writing transaction takes, as its two keys.
    pub writer_lock: (i32, i32),
    pub resolve: ResolveChanges,
    pub log_long_hold: LogLongHold,
    pub stop_over_budget: StopOverBudget,
    /// Writes one line to the host's server log.
    pub log_line: LogLine,
}

impl std::ops::Deref for PostgresStore {
    type Target = sqlx_postgres::PgPool;

    fn deref(&self) -> &sqlx_postgres::PgPool {
        &self.pool
    }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactionMode {
    Read,
    Write,
    /// A write with SQLite foreign keys off, so a migration can rebuild a referenced table; it checks them before commit.
    Migrate,
    /// A write that may run long, as publishing a large snapshot does: PostgreSQL holds it to the long statement and idle limits.
    Publish,
}

/// An owned transaction; abandoning it rolls back, including when an async task is cancelled.
#[derive(Debug)]
pub struct ControlTransaction {
    pub connection: Option<Connection>,
    /// The store it began on, for reads that run in their own short transactions, such as a whole snapshot's nodes.
    pub store: ControlStore,
    pub now: DateTime<Utc>,
    /// How it began: a read transaction never writes, and takes no turn on the writer gate.
    pub mode: TransactionMode,
    pub changes: Changes,
    /// The longest writer hold it saw as it began: its own wait for the lock, or this process's current SQLite writer's turn.
    pub seen_hold: std::time::Duration,
}

/// Test-only counts of writer turns: `now` for the turn running, `most` for the costliest so far, each as statements and SQLite VM steps.
#[cfg(any(test, feature = "test-support"))]
#[derive(Clone, Copy, Debug, Default)]
pub struct WriterTurnCount {
    pub now: (usize, u64),
    pub most: (usize, u64),
}

/// This process's turn to write one control store, and the holder its gate reports until it drops.
#[derive(Debug)]
pub struct WriterTurn {
    pub _turn: tokio::sync::OwnedMutexGuard<()>,
    pub holder: std::sync::Arc<WriterHolder>,
}

/// What holds the writer gate, when it took the database lock, and the work done under that lock.
#[derive(Debug)]
pub struct WriterHolder {
    /// The API route the writer serves, or `background work`.
    pub operation: String,
    pub taken: std::time::Instant,
    /// Set once the writer has the database's writer lock, which another process may hold while this one has the turn.
    pub locked: std::sync::OnceLock<std::time::Instant>,
    /// Statements run under the database's writer lock.
    pub statements: std::sync::atomic::AtomicU64,
    /// The lease step a background writer performs, which names it in place of `operation`.
    pub step: std::sync::OnceLock<LeaseStep>,
    /// The host's job group and principal the writer serves, where it names them.
    pub group: std::sync::OnceLock<Uuid>,
    pub principal: std::sync::OnceLock<Uuid>,
    pub activity: Arc<WriterActivity>,
    /// How the store's host logs a hold over the writer budget.
    pub log_long_hold: LogLongHold,
    /// Whether the store's host stops a writer over its budget.
    pub stop_over_budget: StopOverBudget,
}

impl WriterHolder {
    /// The lease step the writer performs, or the operation it serves.
    pub fn operation_name(&self) -> &str {
        self.step.get().map_or(&self.operation, |step| step.name)
    }

    /// Whether a lock hold this long, running this many statements, is over the writer budget.
    #[must_use]
    pub fn over_budget(held: std::time::Duration, statements: u64) -> bool {
        held > crate::store::constants::WRITER_HOLD_BUDGET
            || statements > crate::store::constants::WRITER_STATEMENT_BUDGET
    }

    /// Stop between statements or before commit, while dropping the transaction can still roll it back.
    pub fn check_budget(&self) -> Result<(), ControlError> {
        let Some(locked) = self.locked.get() else {
            return Ok(());
        };
        let statements = self.statements.load(std::sync::atomic::Ordering::Relaxed);
        if Self::over_budget(locked.elapsed(), statements) && (self.stop_over_budget)(self) {
            #[cfg(feature = "test-support")]
            crate::store::_helpers::hold_cpu::note_hold_cpu();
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
            (self.log_long_hold)(self, held, statements);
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
pub struct WriterWait {
    activity: Arc<WriterActivity>,
    operation: String,
    asked: std::time::Instant,
    queued: u64,
}

impl WriterWait {
    /// `operation` joining the writers waiting on `activity`'s store.
    pub fn join(activity: Arc<WriterActivity>, operation: String) -> WriterWait {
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
pub struct WriterActivity {
    pub waiting: std::sync::atomic::AtomicU64,
    samples: Mutex<std::collections::VecDeque<WriterSample>>,
    /// The writer holds over budget today and the longest of the last hour.
    pub budget: Mutex<WriterBudget>,
}

/// Only holds that can still become the longest as earlier ones age out, plus today's count.
#[derive(Debug, Default)]
pub struct WriterBudget {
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

    /// Keep a lock hold of `held` by `operation`, ending at `now`, and whether it went over budget.
    pub fn record(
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

    /// Today's count of holds over budget, and the longest hold of the last hour: when it ended, how long, by what.
    pub fn summary(
        &mut self,
        now: DateTime<Utc>,
    ) -> (u64, Option<(DateTime<Utc>, std::time::Duration, String)>) {
        self.expire(now);
        (self.over, self.longest.front().cloned())
    }
}

/// One writer's wait for its turn, with how many writers were waiting once it joined them, or one writer's hold of the writer lock.
#[derive(Clone, Debug)]
pub struct WriterSample {
    pub at: std::time::Instant,
    /// The API route the writer serves, or `background work`.
    pub operation: String,
    pub took: std::time::Duration,
    /// `Some` for a wait: the writers waiting once it joined them, itself included; `None` for a hold.
    pub queued: Option<u64>,
}

impl WriterActivity {
    /// The writer turns over the last minute of every store this process writes.
    pub fn of_every_store() -> Vec<Arc<WriterActivity>> {
        crate::store::_helpers::writer_gate::writer_activities()
    }

    /// Keep `sample`, dropping those past the window, and the oldest past the sample bound.
    pub fn record(&self, sample: WriterSample) {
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
    pub fn recent(&self) -> Vec<WriterSample> {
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
pub enum Connection {
    Sqlite(SqliteSession),
    Postgres(PostgresSession),
}

/// When a writing transaction took the store's writer lock, on the database clock and on this process's.
#[derive(Clone, Copy, Debug)]
pub struct WriterHold {
    pub now: DateTime<Utc>,
    pub taken: std::time::Instant,
    /// The store's table prefix, for recording the hold once the transaction is abandoned.
    pub prefix: &'static str,
}

/// A SQLite transaction's connection and, for a writer, its turn on this process's gate; dropped uncommitted after a long hold, it records the hold's end before the turn ends.
#[derive(Debug)]
pub struct SqliteSession {
    pub connection: rusqlite::Connection,
    /// Set while a writer may still commit or abandon its hold.
    pub hold: Option<WriterHold>,
    pub turn: Option<WriterTurn>,
}

/// A PostgreSQL transaction; dropped uncommitted after a long hold, it records the hold's end before the lock is let go.
#[derive(Debug)]
pub struct PostgresSession {
    /// `None` only once it has finished.
    pub transaction: Option<sqlx_core::transaction::Transaction<'static, sqlx_postgres::Postgres>>,
    /// Set while a writer may still commit or abandon its hold.
    pub hold: Option<WriterHold>,
    /// A writer's turn on this process's gate, held until the transaction ends.
    pub turn: Option<WriterTurn>,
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
    pub fn transaction(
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
    pub fn hold(&self) -> Option<WriterHold> {
        match self {
            Connection::Sqlite(session) => session.hold,
            Connection::Postgres(session) => session.hold,
        }
    }

    /// A writer's turn on this process's gate.
    pub fn turn(&self) -> Option<&WriterTurn> {
        match self {
            Connection::Sqlite(session) => session.turn.as_ref(),
            Connection::Postgres(session) => session.turn.as_ref(),
        }
    }
}

impl ControlStore {
    /// The hooks the host that opened this store installed.
    pub fn host(&self) -> StoreHost {
        match self {
            Self::Sqlite(sqlite) => sqlite.host,
            Self::Postgres(postgres) => postgres.host,
        }
    }

    /// Retry only a rejected login after the URL file rotates, never a write with an uncertain outcome.
    pub async fn after_rotation<T, F: std::future::Future<Output = Result<T, ControlError>>>(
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

    /// How long a write may wait for the database to answer.
    pub fn write_deadline() -> std::time::Duration {
        crate::store::_helpers::postgres_pool::answer_deadline(TransactionMode::Write)
    }

    /// On PostgreSQL, this process's session for `purpose` outside the pool and the writer gate, its statements held to `limit`; a SQLite store has one writer, so it has none.
    pub fn dedicated_session(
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
    pub fn answered_within<T, E: Into<ControlError>>(
        limit: std::time::Duration,
        request: impl Future<Output = Result<T, E>>,
    ) -> impl Future<Output = Result<T, ControlError>> {
        crate::store::_helpers::postgres_pool::within(limit, request)
    }

    /// The operation in this process holding the store's writer lock, and for how long; `None` while no writer here has it.
    pub fn writer_holder(&self) -> Result<Option<(String, std::time::Duration)>, ControlError> {
        crate::store::_helpers::writer_gate::current_writer(self)
    }

    /// This process's writer turns on this store over the last minute; `None` before its first write.
    pub fn writer_activity(&self) -> Result<Option<Arc<WriterActivity>>, ControlError> {
        crate::store::_helpers::writer_gate::writer_activity(self)
    }

    /// A PostgreSQL store's host, port, database and options (such as its schema), or a SQLite store's file.
    pub fn identity(&self) -> String {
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
    /// What holds this transaction's writer turn, unless it migrates or holds none.
    #[must_use]
    pub fn writer(&self) -> Option<&WriterHolder> {
        if self.mode == TransactionMode::Migrate {
            return None;
        }
        self.connection
            .as_ref()?
            .turn()
            .map(|turn| turn.holder.as_ref())
    }

    /// Whether the store is PostgreSQL, for the few reads written differently there.
    pub fn is_postgres(&self) -> bool {
        matches!(self.connection, Some(Connection::Postgres(_)))
    }

    /// `column`, a compressed body, selected as hexadecimal text, never as bytes, which the store returns one JSON number per byte.
    pub fn hex_column(&self, column: &str) -> String {
        if self.is_postgres() {
            format!("encode({column}, 'hex')")
        } else {
            format!("hex({column})")
        }
    }

    /// `expression`, hexadecimal text such as a JSON field, as the bytes it spells, to store as a body.
    pub fn unhex_value(&self, expression: &str) -> String {
        if self.is_postgres() {
            format!("decode({expression}, 'hex')")
        } else {
            format!("unhex({expression})")
        }
    }

    /// `rows` in order, split so each part's JSON array, with its brackets and commas, is at most `JSON_STATEMENT_BYTES`; a larger row goes alone.
    pub fn json_chunks(rows: Vec<Value>) -> Vec<Vec<Value>> {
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
    pub fn body_rows(bodies: BTreeMap<String, Vec<u8>>) -> Vec<String> {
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
    pub fn json_rows(&self, parameter: &str, columns: &[(&str, &str)]) -> String {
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
    pub fn json_cell(&self, parameter: Parameter) -> Value {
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
    pub fn byte_order(&self, column: &str) -> String {
        if self.is_postgres() {
            format!("{column} COLLATE \"C\"")
        } else {
            column.to_owned()
        }
    }
}

/// A change a transaction made, in the host's own encoding; the store keeps each once and hands them to the host's resolver at commit.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ChangeKey(pub String);

/// The changes a transaction made, each kept once.
#[derive(Clone, Debug, Default)]
pub struct Changes(pub BTreeSet<ChangeKey>);

impl Changes {
    /// Keep `change` for the commit; true when the transaction had not made it yet.
    pub fn insert(&mut self, change: impl Into<ChangeKey>) -> bool {
        self.0.insert(change.into())
    }
}

/// What the host made of a transaction's changes: payloads PostgreSQL notifies listeners with inside the transaction, and what a SQLite commit delivers in this process once it succeeds.
#[derive(Debug, Default)]
pub struct ResolvedChanges {
    pub notices: Vec<String>,
    pub after_commit: Option<Box<dyn AfterCommit>>,
}

/// The type a NULL parameter binds as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NullKind {
    Text,
    Integer,
    Real,
    Blob,
    Timestamp,
    Json,
    Boolean,
}

/// Parameters keep their PostgreSQL types; SQLite uses their corresponding storage classes.
#[derive(Clone, Debug)]
pub enum Parameter {
    Null(NullKind),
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
    pub fn postgres_type(&self) -> &'static str {
        match self {
            Self::Text(_)
            | Self::OptionalText(_)
            | Self::Bytes(_)
            | Self::Null(NullKind::Text | NullKind::Blob) => "TEXT",
            Self::Integer(_) | Self::Null(NullKind::Integer) => "BIGINT",
            Self::Real(_) | Self::Null(NullKind::Real) => "DOUBLE PRECISION",
            Self::Json(_) | Self::Null(NullKind::Json) => "JSONB",
            Self::Boolean(_) | Self::Null(NullKind::Boolean) => "BOOLEAN",
            Self::Id(_) | Self::OptionalId(_) => "UUID",
            Self::Time(_) | Self::OptionalTime(_) | Self::Null(NullKind::Timestamp) => {
                "TIMESTAMPTZ"
            }
        }
    }

    /// Numbered placeholders for the parameters at these positions, such as an IN list.
    pub fn placeholders(positions: std::ops::RangeInclusive<usize>) -> String {
        positions
            .map(|index| format!("${index}"))
            .collect::<Vec<_>>()
            .join(",")
    }
}

/// The messages a committed SQLite transaction sends on its file's channel.
#[derive(Debug)]
pub(crate) struct SqliteDelivery<M> {
    pub(crate) sender: tokio::sync::broadcast::Sender<M>,
    pub(crate) messages: Vec<M>,
}

impl<M: std::fmt::Debug + Send> crate::store::types::AfterCommit for SqliteDelivery<M> {
    fn deliver(self: Box<Self>) {
        for message in self.messages {
            let _ = self.sender.send(message);
        }
    }
}
