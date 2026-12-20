//! Body limits, media types and timeouts every API server and client shares.

pub const BODY_BYTES: usize = 64 * 1024 * 1024;

/// The unbranded name in the shared route annotations, replaced by the host's header.
pub(crate) const CSRF_HEADER: &str = "x-csrf";

/// The most of a server's refusal reason a client keeps, so a proxy's long answer can't fill a run's record.
pub const MAX_REFUSAL_REASON_CHARS: usize = 1000;

/// Causes of a 503 that say the control database is busy rather than down, so a client waits and sends the same request again.
pub const BUSY_STORE_CASES: [dagnet_store::causes::models::ControlCauseCase; 3] = [
    dagnet_store::causes::models::ControlCauseCase::PoolExhausted,
    dagnet_store::causes::models::ControlCauseCase::Locked,
    dagnet_store::causes::models::ControlCauseCase::SessionCutOff,
];

/// A gzip body may decompress to this many bytes; a parsed snapshot holds about 7.6 times its JSON size.
pub const DECOMPRESSED_BODY_BYTES: usize = 320 * 1024 * 1024;

pub const GZIP_ENCODING: &str = "gzip";

pub const IDENTITY_ENCODING: &str = "identity";

pub const JSON_MEDIA_TYPE: &str = "application/json";

pub const HTTP_SCHEME: &str = "http";

pub const LOOPBACK_HOST: &str = "localhost";

/// How long an outbound API request may take, from sending it to the end of its answer.
pub const API_REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// How long an outbound API request may take to connect.
pub const API_CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
