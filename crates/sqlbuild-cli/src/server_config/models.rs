//! Each section of `server.toml`; a flag given on the command line overrides the file.

use std::net::IpAddr;
use std::num::NonZeroU32;

use sqlbuild_orchestration::api::models::{OidcAuthentication, TrustedProxyAuthentication};

use crate::workers::models::Launchers;

#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ServerConfig {
    #[serde(default)]
    pub(crate) server: ServerSection,
    #[serde(default)]
    pub(crate) retention: RetentionSection,
    #[serde(default)]
    pub(crate) output: OutputSection,
    pub(crate) oidc: Option<OidcAuthentication>,
    pub(crate) trusted_proxy: Option<TrustedProxyAuthentication>,
    #[serde(default)]
    pub(crate) launchers: Launchers,
}

/// The listener, control database variable and pool size, password sign-in, default role, scheduler, attention snooze, stale-claim timeout, cancel grace cap, slow-request limit, Recall request threshold, snapshot cache size, anonymous republish and anonymous run reads.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ServerSection {
    pub(crate) host: Option<IpAddr>,
    pub(crate) port: Option<u16>,
    pub(crate) database_env: Option<String>,
    /// Connections the PostgreSQL control database pool may open; by default 10 plus 2 per launcher worker.
    pub(crate) database_connections: Option<NonZeroU32>,
    pub(crate) password_origin: Option<String>,
    pub(crate) default_role: Option<String>,
    pub(crate) scheduler: Option<bool>,
    pub(crate) attention_snooze: Option<String>,
    /// How long a lost run blocks the nodes it may still write, such as `30m`.
    pub(crate) stale_claim_timeout: Option<String>,
    /// The longest a stopping worker's Python steps get to run their cancel callbacks, whatever grace they report, such as `10m`.
    pub(crate) max_cancel_grace: Option<String>,
    /// Milliseconds an API request takes before the server logs where its time went.
    pub(crate) slow_request_ms: Option<u32>,
    /// Milliseconds an API request takes before the server records it in Recall's `server_requests`.
    pub(crate) server_request_threshold_ms: Option<u32>,
    /// Estimated decoded bytes of snapshots kept for page reads to share, as a number or text such as `"1GiB"`.
    pub(crate) snapshot_cache: Option<ByteCount>,
    /// Whether republish, its status and the discovered sets take requests without credentials.
    pub(crate) allow_anonymous_republish: Option<bool>,
    /// Each listed location's own answer, by location ID, overriding `allow_anonymous_republish`.
    #[serde(default)]
    pub(crate) anonymous_republish_locations: std::collections::BTreeMap<uuid::Uuid, bool>,
    /// Whether run lists, run details and run logs take requests without credentials.
    #[serde(default)]
    pub(crate) anonymous_run_reads: AnonymousRunReadsSection,
}

/// `[server.anonymous_run_reads]`: off unless `enabled`; `permissions` must hold `view.runs`, and `view.evidence` adds output and error text.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AnonymousRunReadsSection {
    #[serde(default)]
    pub(crate) enabled: bool,
    #[serde(default)]
    pub(crate) permissions: Vec<RunReadPermission>,
}

/// A permission `[server.anonymous_run_reads]` can give requests without credentials.
#[derive(Debug, PartialEq, Eq, serde::Deserialize)]
pub(crate) enum RunReadPermission {
    #[serde(rename = "view.runs")]
    ViewRuns,
    #[serde(rename = "view.evidence")]
    ViewEvidence,
}

/// How long the server keeps statistics, audit records, snapshots, run logs, state history, snapshot file copies and recorded requests.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RetentionSection {
    pub(crate) statistics_days: Option<u16>,
    pub(crate) audit_days: Option<u16>,
    pub(crate) snapshot_count: Option<u16>,
    pub(crate) run_log_days: Option<u16>,
    pub(crate) run_log_count: Option<u16>,
    pub(crate) state_history_versions: Option<u16>,
    /// Days a finished run's output stays in the output store; defaults to `run_log_days`.
    pub(crate) run_output_days: Option<u16>,
    /// Days a location's copy of an older snapshot's files stays after its last publish or run.
    pub(crate) snapshot_files_days: Option<u16>,
    /// Days the control database keeps the requests the server recorded in Recall.
    pub(crate) server_request_days: Option<u16>,
}

/// Where run output is kept and how much of one run is kept.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OutputSection {
    /// `file:///path` or `s3://bucket/prefix`; by default `output` beside a SQLite control store.
    pub(crate) store: Option<String>,
    /// Bytes, as a number or text such as `"20GB"`; past it a run keeps its first and last parts.
    pub(crate) max_bytes_per_run: Option<ByteCount>,
}

/// A byte count written as a number or as text with a unit, such as `"500MB"` or `"2GiB"`.
#[derive(Debug, serde::Deserialize)]
#[serde(untagged)]
pub(crate) enum ByteCount {
    Number(u64),
    Text(String),
}
