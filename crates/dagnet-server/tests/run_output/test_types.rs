pub(crate) struct OutputUploadTestCase {
    pub(crate) description: &'static str,
    /// Each write: the stream and its bytes.
    pub(crate) writes: Vec<(crate::run_output::models::OutputStream, Vec<u8>)>,
    /// Whether the sender has already had a batch refused.
    pub(crate) refused_before: bool,
    /// Batches queued, the text bytes they hold, and how many replacement characters that text has.
    pub(crate) expected_queued: (usize, usize, usize),
}

/// Writes read at given milliseconds, and the segments they make with their read times.
pub(crate) struct OutputReadTimeTestCase {
    pub(crate) description: &'static str,
    pub(crate) writes: Vec<(Vec<u8>, i64)>,
    pub(crate) expected_segments: Vec<(&'static str, i64)>,
}
