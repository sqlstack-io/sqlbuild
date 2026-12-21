//! The server's own HTTP limits, cookies, headers and paths.

pub(crate) const HEARTBEAT_PATH: &str = "/api/runs/{run_id}/heartbeat";
pub(crate) const RUN_EVENT_PATH: &str = "/api/runs/{run_id}/events";
/// The `If-None-Match` tag that matches any current representation.
pub(crate) const ANY_ETAG: &str = "*";
pub(crate) const PASSWORD_COOKIE: &str = "__Host-sqb-session";
pub(crate) const PASSWORD_CSRF_COOKIE: &str = "__Host-sqb-csrf";
pub(crate) const PASSWORD_CSRF_HEADER: &str = "x-sqb-csrf";
pub(crate) const PROXY_USER_HEADER: &str = "x-sqb-user";
pub(crate) const OIDC_FLOW_COOKIE: &str = "__Host-sqb-oidc";
#[cfg(unix)]
pub(crate) const DOCKER_IMAGE_HEX_LENGTH: usize = 64;
/// The response header that names each request, as its error body and the server log do.
pub(crate) const REQUEST_ID_HEADER: &str = "x-request-id";
/// The path prefix of the requests that address one run.
pub(crate) const RUNS_PATH_PREFIX: &str = "/api/runs/";

/// How often the change relay notifies itself to check that its LISTEN session still receives.
pub(crate) const CHANGE_PROBE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);
/// How long the change relay waits for its own notification before it replaces the LISTEN session.
pub(crate) const CHANGE_PROBE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(10);
pub(crate) const BROWSER_NAMES: dagnet_server::api::models::BrowserNames =
    dagnet_server::api::models::BrowserNames {
        session_cookie: PASSWORD_COOKIE,
        csrf_cookie: PASSWORD_CSRF_COOKIE,
        csrf_header: PASSWORD_CSRF_HEADER,
        key_prefix: crate::authorization::constants::SERVICE_KEY_PREFIX,
    };
pub(crate) const LOGIN_PAGE: dagnet_server::api::models::LoginPage =
    dagnet_server::api::models::LoginPage {
        product: "SQLBuild",
        command: "sqb",
        browser: BROWSER_NAMES,
        return_cookie: "__Host-sqb-cli-return",
        flow_cookie: OIDC_FLOW_COOKIE,
        username_header: PROXY_USER_HEADER,
        principal_prefix: crate::authorization::constants::PROXY_PRINCIPAL_PREFIX,
    };
