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
