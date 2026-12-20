//! Person login bounds and user-owned credential storage names.

pub(super) const SECRET_BYTES: usize = 32;
pub(super) const POLL_SECONDS: u64 = 1;
pub(super) const LOGIN_SECONDS: u64 = 300;
pub(super) const REQUEST_SECONDS: u64 = 15;
pub(super) const CREDENTIALS: dagnet_cli::person_login::models::CredentialStore =
    dagnet_cli::person_login::models::CredentialStore {
        service: "sqlbuild-cli",
        directory: ".config/sqlbuild/credentials",
    };
/// Overrides `[control] server` and `[control] location`; an extra trusted CA for the server.
pub(super) const CONTROL_SERVER_ENV: &str = "SQLBUILD_CONTROL_SERVER";
pub(super) const CONTROL_LOCATION_ENV: &str = "SQLBUILD_CONTROL_LOCATION";
pub(super) const CONTROL_CA_CERT_ENV: &str = "SQLBUILD_CONTROL_CA_CERT";
/// A post-build sync request gives up after this long so the build's exit is never held.
pub(super) const BUILD_SYNC_SECONDS: u64 = 5;

/// The login mode a server without sign-in for people reports.
pub(super) const KEYS_ONLY_MODE: &str = "keys";
/// Runs `sqb runs` reads a page while it filters, and the most pages it reads.
pub(super) const RUN_PAGE_SIZE: usize = 100;
pub(super) const RUN_PAGES: usize = 10;
/// Failed nodes whose error `sqb runs show` reads.
pub(super) const NODE_ERRORS_SHOWN: usize = 10;
/// Output lines one read returns at most, as the server caps them.
pub(super) const OUTPUT_PAGE_ROWS: u32 = 2_000;
/// How long `sqb logs --follow` waits before reading new lines.
pub(super) const FOLLOW_POLL_MILLIS: u64 = 1_000;
/// A run node's status once it failed.
pub(crate) const FAILED_NODE: &str = "failed";
