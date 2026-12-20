//! Cases that alter a disposable schema to verify startup rejection.

use crate::control_store::tests::store_test_types::Backend;

#[derive(Debug)]
pub(super) struct SchemaRejectionCase {
    pub(super) description: &'static str,
    pub(super) update_sql: &'static str,
}

pub(super) struct UnknownKindTestCase {
    pub(super) description: &'static str,
    pub(super) backend: Backend,
    pub(super) document: &'static str,
    pub(super) expected_refusal: (&'static str, usize),
}

#[derive(Debug)]
pub(super) struct SnapshotTestCase {
    pub(super) description: &'static str,
    pub(super) backend: Backend,
    pub(super) expected_generation: i64,
}

#[derive(Debug)]
pub(super) struct RecoveryTestCase {
    pub(super) description: &'static str,
    pub(super) expected_generation: i64,
}

#[derive(Debug)]
pub(super) struct SnapshotRetentionTestCase {
    pub(super) description: &'static str,
    pub(super) backend: Backend,
    pub(super) expected_generations: &'static [i64],
}

#[derive(Debug)]
pub(super) struct ConnectionDetailsTestCase {
    pub(super) description: &'static str,
    pub(super) adapter: &'static str,
    pub(super) settings: serde_json::Value,
    pub(super) expected_details: serde_json::Value,
}

#[derive(Debug)]
pub(super) struct WholeSnapshotReadTestCase {
    pub(super) description: &'static str,
    pub(super) backend: Backend,
    /// Nodes `current_snapshot`, the shared read and a one-node selection return, and the shared copies two concurrent reads hold.
    pub(super) expected_reads: WholeSnapshotReads,
}

/// What each snapshot reader returned for the two-node test snapshot.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct WholeSnapshotReads {
    pub(super) current_nodes: usize,
    pub(super) current_sources: usize,
    pub(super) current_documents: usize,
    pub(super) shared_nodes: usize,
    pub(super) selected_nodes: usize,
    pub(super) one_shared_copy: bool,
}

#[derive(Debug)]
pub(super) struct StoredBodyTestCase {
    pub(super) description: &'static str,
    pub(super) stored: serde_json::Value,
    pub(super) expected_decoded: Result<&'static [u8], &'static str>,
}

#[derive(Debug)]
pub(super) struct DecodeBudgetTestCase {
    pub(super) description: &'static str,
    pub(super) backend: Backend,
    /// Whether the read finished while every MiB of the budget was held elsewhere, and how many nodes it read once freed.
    pub(super) expected_wait: (bool, usize),
}

pub(super) struct WarmedSnapshotTestCase {
    pub(super) description: &'static str,
    pub(super) backend: Backend,
    /// Whether the publication's snapshot was decoded before anyone read it, and whether `current_snapshot` then finished while every MiB of the budget was held elsewhere.
    pub(super) expected_reads: (bool, bool),
}

/// A location's three snapshots, all published long ago, with one run on the first; which keep their file copies.
#[derive(Debug)]
pub(super) struct SnapshotFilesKeptTestCase {
    pub(super) description: &'static str,
    pub(super) backend: Backend,
    /// Days since the run on the first snapshot ended; none while it is still queued.
    pub(super) run_ended_days_ago: Option<i64>,
    pub(super) expected_generations: &'static [i64],
}

#[derive(Debug)]
pub(super) struct NeededFunctionsTestCase {
    pub(super) description: &'static str,
    pub(super) selection: &'static [&'static str],
    /// The functions the selection may gain, as the run it narrows writes them.
    pub(super) allowed: &'static [&'static str],
    /// The selection with the functions a build of it plans.
    pub(super) expected_needed: &'static [&'static str],
}

#[derive(Debug)]
pub(super) struct SnapshotCacheTestCase {
    pub(super) description: &'static str,
    pub(super) backend: Backend,
    /// A cache of its own with this many bytes of room; `None` reads through the server's shared cache.
    pub(super) capacity: Option<u64>,
    /// Whether `prod`, `staging` and the development snapshot were still decoded at their second read, and the own cache's summary up to its held bytes with whether a second summary was empty.
    pub(super) expected_reads: ([bool; 3], Option<(&'static str, bool)>),
}

/// On SQLite, `snapshots.0` and then `snapshots.1` unreferenced snapshots of one target, collected down to the newest ten: the larger store's costliest collection writer turn takes at most `expected_most_growth_percent` percent of the smaller's VM steps, and each keeps `expected_kept`.
pub(crate) struct SnapshotCollectionCostTestCase {
    pub(crate) description: &'static str,
    pub(crate) snapshots: (i64, i64),
    pub(crate) expected_most_growth_percent: u64,
    pub(crate) expected_kept: usize,
}

#[derive(Debug)]
pub(super) struct UnchangedNodeRetentionTestCase {
    pub(super) description: &'static str,
    pub(super) backend: Backend,
    /// Whether the current snapshot still reads the unchanged node exactly as published.
    pub(super) expected_unchanged_node_whole: bool,
}

#[derive(Debug)]
pub(super) struct PublicationTurnsTestCase {
    pub(super) description: &'static str,
    pub(super) backend: Backend,
    pub(super) nodes: usize,
    /// For the first publication, then the same content republished: its staging turns, the most statements any staging turn issued, and the statements of its final turn.
    pub(super) expected_turns: [PublicationTurns; 2],
}

#[derive(Debug)]
pub(super) struct LargePublicationTestCase {
    pub(super) description: &'static str,
    pub(super) rounds: usize,
    pub(super) backends: [Backend; 2],
    pub(super) expected_final_turn_statements: [usize; 2],
}

/// One first publication of a large project: how long its writer held the lock, `None` when it was stopped at the time limit, the CPU time the process used meanwhile, `None` if the platform reported none, and its final turn's statements.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct HoldSample {
    pub(super) held: Option<std::time::Duration>,
    pub(super) cpu: Option<std::time::Duration>,
    pub(super) final_turn_statements: usize,
}

/// The writer turns one publication took.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct PublicationTurns {
    pub(super) staging_turns: usize,
    pub(super) largest_staging_turn: usize,
    pub(super) final_turn_statements: usize,
}

#[derive(Debug)]
pub(super) struct CollectedBodyTestCase {
    pub(super) description: &'static str,
    pub(super) backend: Backend,
    pub(super) expected_whole: bool,
}

#[derive(Debug)]
pub(super) struct SourceLinksTestCase {
    pub(super) description: &'static str,
    pub(super) backend: Backend,
    pub(super) expected_links: usize,
}

#[derive(Debug)]
pub(super) struct ChangeDetailTestCase {
    pub(super) description: &'static str,
    pub(super) backend: Backend,
    /// The newest publication's changes as people list them.
    pub(super) expected_changes: serde_json::Value,
}
