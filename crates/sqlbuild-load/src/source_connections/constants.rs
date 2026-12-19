//! Names in the SQLLoad project a set of source connections is read as.

/// The project table that holds the connections.
pub(crate) const CONNECTIONS: &str = "connections";

/// The setting that names a connection's kind.
pub(crate) const CONNECTION_KIND_KEY: &str = "kind";

/// The kind of an ODBC connection, which SQLBuild doesn't support as a source.
pub(crate) const ODBC_KIND: &str = "odbc";
