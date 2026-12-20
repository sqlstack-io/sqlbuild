//! Each section of `server.toml`; a flag given on the command line overrides the file.

use std::net::IpAddr;
use std::num::NonZeroU32;

/// The listener, control database variable and pool size, password sign-in, default role, scheduler, attention snooze, stale-claim timeout, cancel grace cap, slow-request limit, diagnostics request threshold, snapshot cache size, anonymous republish and anonymous run reads.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerSection {
    pub host: Option<IpAddr>,
    pub port: Option<u16>,
    pub database_env: Option<String>,
    /// Connections the PostgreSQL control database pool may open; by default 10 plus 2 per launcher worker.
    pub database_connections: Option<NonZeroU32>,
    pub password_origin: Option<String>,
    pub default_role: Option<String>,
    pub scheduler: Option<bool>,
    pub attention_snooze: Option<String>,
    /// How long a lost run blocks the nodes it may still write, such as `30m`.
    pub stale_claim_timeout: Option<String>,
    /// The longest a stopping worker's Python steps get to run their cancel callbacks, whatever grace they report, such as `10m`.
    pub max_cancel_grace: Option<String>,
    /// Milliseconds an API request takes before the server logs where its time went.
    pub slow_request_ms: Option<u32>,
    /// Milliseconds an API request takes before the server records it in diagnostics's `server_requests`.
    pub server_request_threshold_ms: Option<u32>,
    /// Estimated decoded bytes of snapshots kept for page reads to share, as a number or text such as `"1GiB"`.
    pub snapshot_cache: Option<ByteCount>,
    /// Whether republish, its status and the discovered sets take requests without credentials.
    pub allow_anonymous_republish: Option<bool>,
    /// Each listed location's own answer, by location ID, overriding `allow_anonymous_republish`.
    #[serde(default)]
    pub anonymous_republish_locations: std::collections::BTreeMap<uuid::Uuid, bool>,
    /// Whether run lists, run details and run logs take requests without credentials.
    #[serde(default)]
    pub anonymous_run_reads: AnonymousRunReadsSection,
}

/// `[server.anonymous_run_reads]`: off unless `enabled`; `permissions` must hold `view.runs`, and `view.evidence` adds output and error text.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnonymousRunReadsSection {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub permissions: Vec<RunReadPermission>,
}

/// A permission `[server.anonymous_run_reads]` can give requests without credentials.
#[derive(Debug, PartialEq, Eq, serde::Deserialize)]
pub enum RunReadPermission {
    #[serde(rename = "view.runs")]
    ViewRuns,
    #[serde(rename = "view.evidence")]
    ViewEvidence,
}

/// How long the server keeps statistics, audit records, snapshots, run logs, state history, snapshot file copies and recorded requests.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetentionSection {
    pub statistics_days: Option<u16>,
    pub audit_days: Option<u16>,
    pub snapshot_count: Option<u16>,
    pub run_log_days: Option<u16>,
    pub run_log_count: Option<u16>,
    pub state_history_versions: Option<u16>,
    /// Days a finished run's output stays in the output store; defaults to `run_log_days`.
    pub run_output_days: Option<u16>,
    /// Days a location's copy of an older snapshot's files stays after its last publish or run.
    pub snapshot_files_days: Option<u16>,
    /// Days the control database keeps the requests the server recorded in diagnostics.
    pub server_request_days: Option<u16>,
}

/// Where run output is kept and how much of one run is kept.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputSection {
    /// `file:///path` or `s3://bucket/prefix`; by default `output` beside a SQLite control store.
    pub store: Option<String>,
    /// Bytes, as a number or text such as `"20GB"`; past it a run keeps its first and last parts.
    pub max_bytes_per_run: Option<ByteCount>,
}

/// A byte count written as a number or as text with a unit, such as `"500MB"` or `"2GiB"`.
#[derive(Debug, serde::Deserialize)]
#[serde(untagged)]
pub enum ByteCount {
    Number(u64),
    Text(String),
}
