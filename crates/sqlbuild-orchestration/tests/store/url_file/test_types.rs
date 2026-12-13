//! Cases for a control database password rotated through the server's URL file.

#[derive(Debug)]
pub(super) struct RotationTestCase {
    pub(super) description: &'static str,
    /// The password the file holds after the database's password changes to `second`.
    pub(super) rewritten: &'static str,
    /// Whether each of four transactions begun after the change commits, and whether one begun before it still commits.
    pub(super) expected_reads: (Vec<bool>, bool),
}
