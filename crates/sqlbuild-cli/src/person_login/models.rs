//! Only public identity is printable; persisted session material is always redacted.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlbuild_orchestration::credentials::models::SessionIdentity;

#[derive(Debug)]
pub(crate) struct LoginOptions {
    pub(crate) action: LoginAction,
    pub(crate) server: String,
    pub(crate) ca: Option<std::path::PathBuf>,
    pub(crate) no_browser: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LoginAction {
    Start,
    Status,
    Logout,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PersonCredential {
    pub(super) identity: SessionIdentity,
    pub(super) bearer: String,
}

impl std::fmt::Debug for PersonCredential {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PersonCredential")
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
pub(super) struct LoginFlow {
    pub(super) browser_code: String,
    pub(super) expires_at: DateTime<Utc>,
}

impl std::fmt::Debug for LoginFlow {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LoginFlow")
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub(super) struct PersonClient {
    pub(super) client: reqwest::Client,
    pub(super) origin: String,
}

/// The parts of `GET /api/control/bootstrap` that name the location targets a person can view.
#[derive(Debug, Deserialize)]
pub(super) struct Bootstrap {
    pub(super) access: BootstrapAccess,
}

#[derive(Debug, Deserialize)]
pub(super) struct BootstrapAccess {
    pub(super) locations: Vec<LocationTarget>,
}

#[derive(Debug, Deserialize)]
pub(super) struct LocationTarget {
    pub(super) location_id: uuid::Uuid,
    pub(super) name: String,
    pub(super) target: String,
}

/// Who reads runs: the client, with the saved session or an API key on it, or neither.
#[derive(Debug)]
pub(crate) struct RunReader<'a> {
    pub(super) person: &'a PersonClient,
    pub(super) session: Option<&'a PersonCredential>,
    /// Whether the client carries `SQLBUILD_API_KEY`.
    pub(super) keyed: bool,
}

/// Which runs `sqb runs` lists: newest first, at most `limit` that have `status` and run `job` when given.
#[derive(Debug)]
pub(crate) struct RunsFilter {
    pub(crate) status: Option<sqlbuild_orchestration::runs::models::RunStatus>,
    pub(crate) job: Option<String>,
    pub(crate) limit: usize,
}

/// What `sqb runs show` reads of one run.
#[derive(Debug, Serialize)]
pub(crate) struct RunDetails {
    pub(crate) run: sqlbuild_orchestration::runs::models::RunRecord,
    /// Its group run, its member runs, the run it reruns and its reruns, newest first.
    pub(crate) related: Vec<sqlbuild_orchestration::runs::models::RunRecord>,
    pub(crate) nodes: Vec<sqlbuild_orchestration::runs::models::RunNodeRecord>,
    /// A group run's failed member nodes and what they held back.
    pub(crate) root_failures:
        Vec<sqlbuild_orchestration::group_outcomes::models::JobGroupRootFailure>,
    /// Each failed node's error, when the reader may see error text.
    pub(crate) errors: Vec<sqlbuild_orchestration::runs::models::RunNodeFailure>,
    /// Why error text was left out, when it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) errors_withheld: Option<String>,
}

/// Which output `sqb logs` reads: the last `tail` lines of the run, or of one node or stream, then new lines until the run ends when `follow`.
#[derive(Debug)]
pub(crate) struct LogsRequest {
    pub(crate) run_id: uuid::Uuid,
    pub(crate) node: Option<String>,
    pub(crate) stream: Option<sqlbuild_orchestration::run_output::models::OutputStream>,
    pub(crate) tail: u32,
    pub(crate) follow: bool,
}
