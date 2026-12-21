pub const HTTPS_SCHEME: &str = "https";
/// The port a browser leaves out of an HTTP authority.
pub const HTTP_PORT: u16 = 80;
/// The port a browser leaves out of an HTTPS authority.
pub const HTTPS_PORT: u16 = 443;
pub const ROOT_PATH: &str = "/";
pub const UI_INDEX_PATH: &str = "/index.html";
pub const UI_IMMUTABLE_PREFIX: &str = "/_app/immutable/";
/// The page's own meta policy carries every other directive; a meta tag cannot set frame-ancestors.
pub const UI_FRAME_POLICY: &str = "frame-ancestors 'none'";
pub const API_PATH: &str = "/api";
pub const API_PREFIX: &str = "/api/";
pub const AUTH_PREFIX: &str = "/auth/";
/// Percent-encoded dot, slash and backslash: a UI path carrying one is refused, never decoded.
pub const UI_REFUSED_ENCODINGS: [&str; 3] = ["%2e", "%2f", "%5c"];
pub const UI_DOT_SEGMENTS: [&str; 2] = [".", ".."];
pub const UI_DOUBLE_SLASH: &str = "//";
pub(crate) const OIDC_RESPONSE_BYTES: usize = 1024 * 1024;
/// Headers a trusted proxy's identity headers may not reuse: browsers, the proxy or this server own them.
pub(crate) const PROXY_RESERVED_HEADERS: [&str; 17] = [
    "accept",
    "authorization",
    "connection",
    "content-length",
    "content-type",
    "cookie",
    "forwarded",
    "host",
    "origin",
    "proxy-authorization",
    "referer",
    "user-agent",
    "via",
    "x-forwarded-for",
    "x-forwarded-host",
    "x-forwarded-proto",
    "x-real-ip",
];
/// The prefix of the fetch-metadata headers browsers set, which identity headers may not reuse.
pub(crate) const PROXY_RESERVED_HEADER_PREFIX: &str = "sec-";
/// The peers a trusted proxy on the server's own host connects from, by IPv4 or IPv6 loopback.
pub(crate) const LOOPBACK_PROXY_PEERS: [std::net::IpAddr; 2] = [
    std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
    std::net::IpAddr::V6(std::net::Ipv6Addr::LOCALHOST),
];
/// The `Host` names a proxy on the server's own host sends, with any port, besides the origin's.
pub(crate) const PROXY_LOOPBACK_HOSTS: [&str; 3] = ["127.0.0.1", "localhost", "[::1]"];
/// The longest proxy username, after trimming and lowercasing.
pub(crate) const PROXY_USERNAME_CHARS: usize = 128;
/// The longest display name or email address a proxy may report.
pub(crate) const PROXY_PROFILE_CHARS: usize = 256;
/// How many untrusted header-carrying peers are logged before the rest go unlogged.
pub(crate) const PROXY_NOTED_SOURCES: usize = 32;
/// What a streamed response sends so a proxy neither caches, compresses nor buffers it.
pub const STREAM_CACHE_CONTROL: &str = "no-cache, no-transform";
pub const STREAM_BUFFERING_HEADER: &str = "x-accel-buffering";
pub(crate) const EVENT_STREAM_MEDIA_TYPE: &str = "text/event-stream";
/// Two 1024-byte passwords can each expand sixfold through JSON escaping.
pub const PASSWORD_BODY_BYTES: usize = 16 * 1024;
/// Placeholder used until a host supplies its CSRF header in the login contract.
pub(crate) const CSRF_HEADER: &str = "x-csrf";
/// The response header that names each request, as its error body and the server log do.
pub(crate) const REQUEST_ID_HEADER: &str = "x-request-id";
/// The path prefix of the requests that address one run.
pub(crate) const RUNS_PATH_PREFIX: &str = "/api/runs/";
pub const HEARTBEAT_PATH: &str = "/api/runs/{run_id}/heartbeat";
pub const RUN_EVENT_PATH: &str = "/api/runs/{run_id}/events";
/// The audit action of a location request refused because the location runs another host release.
pub const RELEASE_REFUSED: &str = "location.release_refused";
/// A location retrying with another release has its refusal audited at most once an hour per release it names, unless it checked in between.
pub(crate) const RELEASE_REFUSAL_INTERVAL_SECONDS: i64 = 3600;
/// A refusal is audited at most once in this many seconds per release it names, even while another process of the location checks in.
pub(crate) const RELEASE_REFUSAL_REPEAT_SECONDS: i64 = 60;
/// The `If-None-Match` tag that matches any current representation.
pub(crate) const ANY_ETAG: &str = "*";
/// The audit action of a work request refused because the server doesn't know the asking location process for its target.
pub(crate) const WORK_REFUSED: &str = "location.work_refused";
/// A target refused work is audited at most once in this many seconds until it checks in again.
pub(crate) const WORK_REFUSAL_REPEAT_SECONDS: i64 = 30;
/// A target refused work since its last check-in is a problem once the refusals have lasted this long and still go on.
pub(crate) const WORK_REFUSAL_GRACE_SECONDS: i64 = 60;
/// How far back the problem scan reads work refusals; a refusal that lasts is audited again well within it.
pub(crate) const WORK_REFUSAL_WINDOW_SECONDS: i64 = 300;
/// How often the change relay notifies itself to check that its LISTEN session still receives.
pub(crate) const CHANGE_PROBE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);
/// How long the change relay waits for its own notification before it replaces the LISTEN session.
pub(crate) const CHANGE_PROBE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(10);
/// The most changes a worker sends in one batch; the server refuses a larger one.
pub(crate) const MAX_RUN_CHANGE_BATCH: usize = 500;
