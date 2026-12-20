//! The release header SQLBuild's clients name, and the release unit tests run as.

/// The header naming the SQLBuild release of a location or worker; the server refuses every machine request whose release differs from its own.
pub(crate) const VERSION_HEADER: &str = "x-sqlbuild-version";

/// The release unit tests' clients and servers run, which a test's own requests name too.
#[cfg(test)]
pub(crate) const TEST_RELEASE: &str = "0.0.0-test";
