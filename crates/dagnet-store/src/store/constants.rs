//! Control-store limits and schema.

/// The PostgreSQL pool's connection limit outside a server, and a server's before it adds its workers'.
pub const POOL_CONNECTIONS: u32 = 10;
/// The database's `max_connections`, and how many it leaves to clients that aren't superusers.
pub const AVAILABLE_CONNECTIONS_SQL: &str = "SELECT current_setting('max_connections')::int, \
     current_setting('max_connections')::int - current_setting('superuser_reserved_connections')::int \
     - COALESCE(NULLIF(current_setting('reserved_connections', true), '')::int, 0)";
/// How long a request waits for a pooled PostgreSQL connection, in seconds.
pub const POOL_WAIT_SECONDS: u64 = 30;
/// How long one statement may run on a server session before PostgreSQL cancels it.
pub const STATEMENT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);
/// How long a server session may sit idle inside a transaction before PostgreSQL ends it, so a stuck task never holds one open.
pub const IDLE_IN_TRANSACTION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);
/// The least time between two reads of a control database URL file after rejected logins.
pub const URL_FILE_REREAD_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);
/// How much longer than a session's statement limit the server waits for an answer before it treats the connection as lost.
pub const ANSWER_MARGIN: std::time::Duration = std::time::Duration::from_secs(30);
/// Both limits for a migration or the publication of a large snapshot.
pub const LONG_TRANSACTION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(1800);
/// What sqlx 0.8 reports when a connection closes before the server answers its SSL request, as a proxy in front of a database that is down or restarting closes it: it reads no byte and reports its empty buffer as the answer, followed by where in sqlx it did.
pub const CLOSED_BEFORE_SSL_ANSWER: &str = "unexpected response from SSLRequest: 0x00";
/// The savepoint a writer sets right after taking the writer lock, so abandoning a long hold can undo its work and still record the hold before letting go.
pub const WRITER_SAVEPOINT: &str = "{prefix}writer";
/// Records when the last writer hold longer than a location's progress ping interval ended.
pub const RECORD_HOLD_SQL: &str = "INSERT INTO {prefix}writer_holds (singleton, ended_at) VALUES (1, $1) \
     ON CONFLICT (singleton) DO UPDATE SET ended_at=excluded.ended_at";
/// A writer hold longer than this is recorded and logged; locations report progress this often, so a longer hold can stall them.
pub const LONG_WRITER_HOLD: std::time::Duration = std::time::Duration::from_secs(5);
/// The SQLSTATE of a session PostgreSQL ended for sitting idle in a transaction.
pub const IDLE_IN_TRANSACTION_CODE: &str = "25P03";
/// The SQLSTATE of a statement PostgreSQL cancelled, which a statement timeout raises.
pub const QUERY_CANCELED_CODE: &str = "57014";
/// Cut-off sessions kept for the health probe to report; older ones are dropped once logged.
pub const PENDING_CUT_OFFS: usize = 16;
/// The SQLSTATEs of a refused login.
pub const LOGIN_REJECTED_CODES: [&str; 2] = ["28P01", "28000"];

/// How long a SQLite control-store connection waits for another to let go of the database, and for a new file to become a WAL database.
pub const SQLITE_BUSY_WAIT: std::time::Duration = std::time::Duration::from_secs(30);
/// The pause between attempts to make a new SQLite file a WAL database while another connection is doing the same.
pub const WAL_SWITCH_PAUSE: std::time::Duration = std::time::Duration::from_millis(10);

/// A SQLite WAL past this size is reset right after the commit that grew it.
pub const LARGE_WAL_BYTES: u64 = 64 * 1024 * 1024;

/// The most JSON bytes of rows one statement sends as its array parameter, so rows go in a number of statements that grows with their size, never with their count, and no statement grows without bound.
pub const JSON_STATEMENT_BYTES: usize = 4 * 1024 * 1024;

/// How far back a server's writer summary looks.
pub const WRITER_ACTIVITY_WINDOW: std::time::Duration = std::time::Duration::from_secs(60);
/// The most writer waits and holds a store's summary keeps; past it, the oldest drop first.
pub const WRITER_ACTIVITY_SAMPLES: usize = 20_000;
/// A writer holding the database's writer lock longer than this is over budget.
pub const WRITER_HOLD_BUDGET: std::time::Duration = std::time::Duration::from_secs(2);
/// A writer running more statements than this under the writer lock is over budget.
pub const WRITER_STATEMENT_BUDGET: u64 = 50;
/// The longest the change relay waits before listening again after its session failed.
pub const CHANGE_RELISTEN_LONGEST: std::time::Duration = std::time::Duration::from_secs(30);
