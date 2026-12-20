//! How control database failures are recognised and named.

/// What a host is called when its URL names none, such as a local socket.
pub(crate) const UNNAMED_HOST: &str = "the configured host";
/// What a login is called when its URL names no user.
pub(crate) const UNNAMED_USER: &str = "the configured user";
/// Fragments of the resolver's own messages for a name that doesn't resolve, on each platform.
pub(crate) const NAME_LOOKUP_MESSAGES: [&str; 5] = [
    "failed to lookup address",
    "name or service not known",
    "temporary failure in name resolution",
    "nodename nor servname",
    "no such host is known",
];
/// The SQLSTATE of a database with no free connections.
pub(crate) const TOO_MANY_CONNECTIONS_CODE: &str = "53300";
/// The SQLSTATEs of a database shutting down or not yet accepting connections.
pub(crate) const RESTARTING_CODES: [&str; 3] = ["57P01", "57P02", "57P03"];
/// The SQLSTATE class of a lost or failed connection.
pub(crate) const CONNECTION_CLASS: &str = "08";
