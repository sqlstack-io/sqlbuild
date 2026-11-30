/// A project's files and which of them a snapshot's copy holds.
pub(crate) struct WriteSnapshotFilesTestCase {
    pub(crate) description: &'static str,
    /// Each file, relative to the project, and its text.
    pub(crate) files: &'static [(&'static str, &'static str)],
    pub(crate) expected_copied: &'static [&'static str],
    /// How many distinct contents the copy stores.
    pub(crate) expected_contents: usize,
}

/// Copies of two locations sharing one project, and what pruning one location keeps.
pub(crate) struct PruneSnapshotFilesTestCase {
    pub(crate) description: &'static str,
    /// Each copy: whether it belongs to the pruned location, its index, and its one file's text.
    pub(crate) copies: &'static [(bool, usize, &'static str)],
    /// The indexes of the pruned location's kept snapshots.
    pub(crate) kept: &'static [usize],
    /// The indexes of the copies left afterwards, of either location.
    pub(crate) expected_copies: &'static [usize],
    /// The texts whose contents are left afterwards.
    pub(crate) expected_contents: &'static [&'static str],
}

/// One stamped file, what happens to it between the walk and the copy, and what the copy holds.
#[cfg(unix)]
pub(crate) struct CopiedFileTestCase {
    pub(crate) description: &'static str,
    /// The file's mode when the walk stamps it.
    pub(crate) mode: u32,
    /// Files written over after the walk and before the copy, each relative to the project with its text.
    pub(crate) edited: &'static [(&'static str, &'static str)],
    /// The copied file's mode, or none when the copy fails and leaves nothing behind.
    pub(crate) expected_mode: Option<u32>,
}
