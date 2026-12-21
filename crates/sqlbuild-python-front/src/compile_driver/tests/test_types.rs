pub(super) struct OverlaySinkTestCase {
    pub(super) description: &'static str,
    /// `[targets.<target>.sinks.serving]` as sqlbuild.toml sets it, empty when it doesn't.
    pub(super) project: &'static str,
    /// The same table as sqlbuild_local.toml sets it, empty when it doesn't.
    pub(super) local: &'static str,
    pub(super) expected_enabled: bool,
    /// The file deciding whether the sink is on.
    pub(super) expected_decided: &'static str,
    /// The files that set SQLLoad keys, both when each sets some.
    pub(super) expected_file: &'static str,
    /// The file `connection` comes from.
    pub(super) expected_connection_file: &'static str,
}

pub(super) struct ConnectionProblemTestCase {
    pub(super) description: &'static str,
    /// The kind of the source connection `serving_conn`.
    pub(super) kind: &'static str,
    /// The connection the sink names.
    pub(super) connection: &'static str,
    /// The problem's text; `None` when the connection can be used.
    pub(super) expected_problem: Option<&'static str>,
}

pub(super) struct ReadsDestinationCursorTestCase {
    pub(super) description: &'static str,
    /// The sink entry's table keys, as TOML.
    pub(super) settings: &'static str,
    pub(super) expected_reads: bool,
}
