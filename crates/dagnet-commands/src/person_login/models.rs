//! Only public identity is printable; persisted session material is always redacted.

use chrono::{DateTime, Utc};
use dagnet_auth::credentials::models::SessionIdentity;
use serde::{Deserialize, Serialize};

#[derive(Debug)]
pub struct LoginOptions {
    pub action: LoginAction,
    pub server: String,
    pub ca: Option<std::path::PathBuf>,
    pub no_browser: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginAction {
    Start,
    Status,
    Logout,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonCredential {
    pub identity: SessionIdentity,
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
pub struct PersonClient {
    pub client: reqwest::Client,
    pub origin: String,
}

/// Host names used for credentials and CLI messages.
#[derive(Clone, Copy, Debug)]
pub struct LoginHost {
    pub key_env: &'static str,
    pub product: &'static str,
    pub program: &'static str,
    pub credentials: dagnet_cli::person_login::models::CredentialStore,
}
/// Who reads runs: the client, with the saved session or an API key on it, or neither.
#[derive(Debug)]
pub struct RunReader<'a> {
    pub(super) host: LoginHost,
    pub(super) person: &'a PersonClient,
    pub(super) session: Option<&'a PersonCredential>,
    /// Whether the client carries an API key.
    pub(super) keyed: bool,
}

/// Which runs `runs` lists: newest first, at most `limit` that have `status` and run `job` when given.
#[derive(Debug)]
pub struct RunsFilter {
    pub status: Option<dagnet_server::groups::models::RunStatus>,
    pub job: Option<String>,
    pub limit: usize,
}

/// What `runs show` reads of one run.
#[derive(Debug, Serialize)]
pub struct RunDetails<R, N, G, F> {
    pub run: R,
    /// Its group run, its member runs, the run it reruns and its reruns, newest first.
    pub related: Vec<R>,
    pub nodes: Vec<N>,
    /// A group run's failed member nodes and what they held back.
    pub root_failures: Vec<G>,
    /// Each failed node's error, when the reader may see error text.
    pub errors: Vec<F>,
    /// Why error text was left out, when it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors_withheld: Option<String>,
}

/// Which output `logs` reads: the last `tail` lines of the run, or of one node or stream, then new lines until the run ends when `follow`.
#[derive(Debug)]
pub struct LogsRequest {
    pub run_id: uuid::Uuid,
    pub node: Option<String>,
    pub stream: Option<dagnet_server::run_output::models::OutputStream>,
    pub tail: u32,
    pub follow: bool,
}

#[derive(Debug, Deserialize)]
pub(super) struct RunListing<R> {
    pub(super) runs: Vec<R>,
    pub(super) unreadable: Vec<dagnet_server::runs::models::UnreadableRun>,
}

/// The server, its extra CA, and the location target every run read names.
#[derive(Debug)]
pub(super) struct RunScope {
    pub(super) server: String,
    pub(super) ca: Option<std::path::PathBuf>,
    pub(super) location: uuid::Uuid,
    pub(super) target: String,
}
