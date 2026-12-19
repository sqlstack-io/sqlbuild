//! Control-store limits and schema.

/// Keep even dense Recall events below SQLite's bind limit and bound named-parameter lookup costs.
pub(crate) const WORKER_ROWS_PER_INSERT: usize = 64;

/// The PostgreSQL pool's connection limit outside a server, and a server's before it adds its workers'.
pub(crate) const POOL_CONNECTIONS: u32 = 10;
/// The connections a server's default pool adds for each worker its launchers may run at once.
pub(crate) const POOL_CONNECTIONS_PER_WORKER: u32 = 2;
/// The database's `max_connections`, and how many it leaves to clients that aren't superusers.
pub(crate) const AVAILABLE_CONNECTIONS_SQL: &str = "SELECT current_setting('max_connections')::int, \
     current_setting('max_connections')::int - current_setting('superuser_reserved_connections')::int \
     - COALESCE(NULLIF(current_setting('reserved_connections', true), '')::int, 0)";
/// How long a request waits for a pooled PostgreSQL connection, in seconds.
pub(crate) const POOL_WAIT_SECONDS: u64 = 30;
/// How long one statement may run on a server session before PostgreSQL cancels it.
pub(crate) const STATEMENT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);
/// How long a server session may sit idle inside a transaction before PostgreSQL ends it, so a stuck task never holds one open.
pub(crate) const IDLE_IN_TRANSACTION_TIMEOUT: std::time::Duration =
    std::time::Duration::from_secs(120);
/// The least time between two reads of a control database URL file after rejected logins.
pub(crate) const URL_FILE_REREAD_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);
/// How much longer than a session's statement limit the server waits for an answer before it treats the connection as lost.
pub(crate) const ANSWER_MARGIN: std::time::Duration = std::time::Duration::from_secs(30);
/// Both limits for a migration or the publication of a large snapshot.
pub(crate) const LONG_TRANSACTION_TIMEOUT: std::time::Duration =
    std::time::Duration::from_secs(1800);
/// What sqlx 0.8 reports when a connection closes before the server answers its SSL request, as a proxy in front of a database that is down or restarting closes it: it reads no byte and reports its empty buffer as the answer, followed by where in sqlx it did.
pub(crate) const CLOSED_BEFORE_SSL_ANSWER: &str = "unexpected response from SSLRequest: 0x00";
/// The PostgreSQL advisory lock every writing transaction takes, as its two keys.
pub(crate) const WRITER_LOCK_KEYS: (i32, i32) = (1936810572, 1);
/// The savepoint a writer sets right after taking the writer lock, so abandoning a long hold can undo its work and still record the hold before letting go.
pub(crate) const WRITER_SAVEPOINT: &str = "sqb_writer";
/// Records when the last writer hold longer than a location's progress ping interval ended.
pub(crate) const RECORD_HOLD_SQL: &str = "INSERT INTO sqb_writer_holds (singleton, ended_at) VALUES (1, $1) \
     ON CONFLICT (singleton) DO UPDATE SET ended_at=excluded.ended_at";
/// The SQLSTATE of a session PostgreSQL ended for sitting idle in a transaction.
pub(crate) const IDLE_IN_TRANSACTION_CODE: &str = "25P03";
/// The SQLSTATE of a statement PostgreSQL cancelled, which a statement timeout raises.
pub(crate) const QUERY_CANCELED_CODE: &str = "57014";
/// Cut-off sessions kept for the health probe to report; older ones are dropped once logged.
pub(crate) const PENDING_CUT_OFFS: usize = 16;

/// How long a SQLite control-store connection waits for another to let go of the database, and for a new file to become a WAL database.
pub(crate) const SQLITE_BUSY_WAIT: std::time::Duration = std::time::Duration::from_secs(30);
/// The pause between attempts to make a new SQLite file a WAL database while another connection is doing the same.
pub(crate) const WAL_SWITCH_PAUSE: std::time::Duration = std::time::Duration::from_millis(10);

/// A SQLite WAL past this size is reset right after the commit that grew it.
pub(crate) const LARGE_WAL_BYTES: u64 = 64 * 1024 * 1024;

/// The control-store schema template, rendered per database type.
pub(crate) const SCHEMA: &str = include_str!("schema.sql");

/// Indexes, applied on every open; like `SCHEMA`, a change needs a numbered migration.
pub(crate) const INDEXES: &str = include_str!("indexes.sql");

/// Why a run whose pinned snapshot no longer decodes fails on its own.
pub(crate) const UNREADABLE_SNAPSHOT: &str = "this run's snapshot was published by an earlier SQLBuild release and can't be read; rerun it after its location publishes again";
/// The reason a queued run whose own stored record no longer decodes ends failed, followed by the decode error.
pub(crate) const RUN_RECORD_UNREADABLE: &str = "run_record_unreadable";
/// Why a request that reads a published snapshot that no longer decodes, such as a job page, a group run request or an ad hoc plan, fails on its own.
pub(crate) const UNREADABLE_PUBLICATION: &str = "this location's published snapshot came from an earlier SQLBuild release and this server can't read it; it works again after the location publishes again";
/// The most JSON bytes of rows one statement sends as its array parameter, so rows go in a number of statements that grows with their size, never with their count, and no statement grows without bound.
pub(crate) const JSON_STATEMENT_BYTES: usize = 4 * 1024 * 1024;

/// How far back a server's writer summary looks.
pub(crate) const WRITER_ACTIVITY_WINDOW: std::time::Duration = std::time::Duration::from_secs(60);
/// The most writer waits and holds a store's summary keeps; past it, the oldest drop first.
pub(crate) const WRITER_ACTIVITY_SAMPLES: usize = 20_000;
pub(crate) const WRITER_STATEMENT_BUDGET: u64 = 50;
pub(crate) const WRITER_HOLD_BUDGET: std::time::Duration = std::time::Duration::from_secs(2);
pub(crate) const MEMBER_RETRY_OPERATION: &str = "retry-member";
pub(crate) const PROGRESS_NOTIFICATIONS: &str = "SELECT COUNT(pg_notify('sqb_changes_' || md5(current_schema()), \
    jsonb_build_object('Changed', jsonb_build_object('location_id', location_id, \
    'target_hash', encode(sha256(convert_to(target,'UTF8')),'hex'), 'topic', topic))::text)) AS notified \
    FROM sqb_runs CROSS JOIN (VALUES (jsonb_build_object('Run', $1::uuid)), (to_jsonb('NodeStatus'::text))) AS topics(topic) \
    WHERE run_id=$1";
