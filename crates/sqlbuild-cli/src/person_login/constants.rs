//! Person login bounds and user-owned credential storage names.

pub(crate) const LOGIN_HOST: dagnet_commands::person_login::models::LoginHost =
    dagnet_commands::person_login::models::LoginHost {
        program: "sqb",
        key_env: crate::native_commands::constants::API_KEY_VARIABLE,
        server_key: "[control] server",
        product: "SQLBuild",
        credentials: dagnet_cli::person_login::models::CredentialStore {
            service: "sqlbuild-cli",
            directory: ".config/sqlbuild/credentials",
        },
    };
/// Overrides `[control] server` and `[control] location`; an extra trusted CA for the server.
pub(super) const CONTROL_SERVER_ENV: &str = "SQLBUILD_CONTROL_SERVER";
pub(super) const CONTROL_LOCATION_ENV: &str = "SQLBUILD_CONTROL_LOCATION";
pub(super) const CONTROL_CA_CERT_ENV: &str = "SQLBUILD_CONTROL_CA_CERT";
/// What a command signed in over plain HTTP prints first, as DagNet's sign-in commands do.
pub(super) const PLAIN_HTTP_WARNING: &str =
    "Warning: plain HTTP exposes your CLI session to anyone who can read network traffic.\n";
/// A post-build sync request gives up after this long so the build's exit is never held.
pub(super) const BUILD_SYNC_SECONDS: u64 = 5;

/// A run node's status once it failed.
pub(crate) const FAILED_NODE: &str = "failed";
