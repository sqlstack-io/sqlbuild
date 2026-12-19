pub(super) struct OverlaySinkTestCase {
    pub(super) description: &'static str,
    /// `[targets.<target>.sinks.serving]` as sqlbuild.toml sets it, empty when it doesn't.
    pub(super) project: &'static str,
    /// The same table as sqlbuild_local.toml sets it, empty when it doesn't.
    pub(super) local: &'static str,
    pub(super) expected_enabled: bool,
    /// The file deciding whether the sink is on.
    pub(super) expected_decided: &'static str,
    /// The last file to set a SQLLoad key.
    pub(super) expected_file: &'static str,
    /// The file `connection` comes from.
    pub(super) expected_connection_file: &'static str,
}
