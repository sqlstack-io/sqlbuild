//! The file shapes serde reads before their values are checked.

use std::collections::BTreeMap;

use serde::Deserialize;
use toml::Spanned;

/// The job-only fields; the shared ones are read by `read_run_file` from the same text.
#[derive(Deserialize)]
pub(crate) struct RawJob {
    pub(crate) select: Option<Spanned<String>>,
    pub(crate) exclude: Option<Spanned<String>>,
    pub(crate) container_limits: Option<Spanned<toml::Table>>,
    #[serde(default)]
    pub(crate) settings: BTreeMap<String, Spanned<toml::Value>>,
    pub(crate) clone: Option<Spanned<RawClone>>,
    pub(crate) janitor: Option<Spanned<RawJanitor>>,
    /// Only where `[retry]` is written, so a janitor job can refuse it there.
    pub(crate) retry: Option<Spanned<toml::Value>>,
}

/// `[clone]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawClone {
    pub(crate) from: Spanned<String>,
    #[serde(default)]
    pub(crate) hard_copy: bool,
    pub(crate) concurrency: Option<Spanned<i64>>,
}

/// `[janitor]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawJanitor {
    pub(crate) retention_days: Option<Spanned<i64>>,
    pub(crate) direct_state_history_versions: Option<Spanned<i64>>,
    pub(crate) keep_in_use: Option<Spanned<bool>>,
}
