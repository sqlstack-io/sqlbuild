use crate::control_store::tests::store_test_types::Backend;

/// A group whose member starts after a new version publishes mid-run.
pub(crate) struct GroupVersionTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The group file's `pin_version`.
    pub(crate) pin_version: bool,
    pub(crate) expected_policy: dagnet_server::groups::models::VersionPolicy,
    /// The version the later member starts on.
    pub(crate) expected_generation: i64,
    /// Each stale input: node, built on, changed in, and whether the earlier member built it.
    pub(crate) expected_stale_reads: &'static [(&'static str, i64, i64, bool)],
}

pub(crate) struct SkippedVersionTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Each document version 3 replaces, with the DuckShop case entry it takes.
    pub(crate) version_three: &'static [(&'static str, &'static str)],
    /// Each node whose upstream nodes version 3 changes, with its new ones, so the group's jobs wait as declared.
    pub(crate) node_deps: &'static [(&'static str, &'static [&'static str])],
    /// The built-in role of the person who starts the group; none for the test operator, who is no person.
    pub(crate) starter: Option<dagnet_auth::access::models::BuiltinRole>,
    /// The version the later member starts on.
    pub(crate) expected_generation: i64,
    /// Each version the group run lists as skipped: generation, reason code and message.
    pub(crate) expected_skipped: &'static [(i64, &'static str, &'static str)],
    /// The group run's version events: type, severity and message.
    pub(crate) expected_log: &'static [(&'static str, &'static str, &'static str)],
}

pub(crate) struct MovedMemberTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Each document version 2 replaces, with the DuckShop case entry it takes.
    pub(crate) version_two: &'static [(&'static str, &'static str)],
    /// The built-in role of the person who starts the group; none for the test operator, who is no person.
    pub(crate) starter: Option<dagnet_auth::access::models::BuiltinRole>,
    /// What the later member selects and writes once it starts.
    pub(crate) expected_selection: &'static [&'static str],
    pub(crate) expected_write_set: &'static [&'static str],
}
