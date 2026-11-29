//! Test cases of the run output tests.

use crate::run_output::models::{FailureEntry, HeaderCause, ProgressFooter, RunCounts, RunHeader};

pub(super) struct FooterTestCase {
    pub(super) description: &'static str,
    pub(super) footer: ProgressFooter,
    pub(super) columns: usize,
    pub(super) expected_lines: Vec<&'static str>,
}

pub(super) struct HeartbeatTestCase {
    pub(super) description: &'static str,
    pub(super) footer: ProgressFooter,
    pub(super) expected_lines: Vec<&'static str>,
}

pub(super) struct FailuresTestCase {
    pub(super) description: &'static str,
    pub(super) entries: Vec<FailureEntry>,
    pub(super) columns: usize,
    pub(super) expected_text: &'static str,
}

pub(super) struct FailedListTestCase {
    pub(super) description: &'static str,
    pub(super) failed: Vec<(String, String)>,
    pub(super) verbose: bool,
    pub(super) expected_text: &'static str,
}

pub(super) struct CompletionTestCase {
    pub(super) description: &'static str,
    pub(super) counts: RunCounts,
    pub(super) details: Vec<String>,
    /// Items that didn't run, by cause, as the summary line names them.
    pub(super) not_run: Vec<(usize, &'static str)>,
    pub(super) expected_text: &'static str,
}

pub(super) struct HeaderTestCase {
    pub(super) description: &'static str,
    pub(super) header: RunHeader,
    pub(super) columns: usize,
    pub(super) expected_text: &'static str,
}

pub(super) struct CutTestCase {
    pub(super) description: &'static str,
    pub(super) text: &'static str,
    pub(super) width: usize,
    pub(super) expected_text: &'static str,
}

pub(super) struct ReasonTestCase {
    pub(super) description: &'static str,
    pub(super) code: Option<&'static str>,
    pub(super) message: &'static str,
    pub(super) expected_reason: &'static str,
}

pub(super) struct CauseLineTestCase {
    pub(super) description: &'static str,
    /// What happened to the moved items, as the note says it.
    pub(super) outcome: &'static str,
    pub(super) causes: Vec<HeaderCause>,
    pub(super) count: usize,
    pub(super) expected_rollup: &'static str,
    pub(super) expected_note: &'static str,
}

pub(super) struct LiveFrameTestCase {
    pub(super) description: &'static str,
    /// The footer on screen before the frame, and the rows waiting to print.
    pub(super) drawn: Vec<&'static str>,
    pub(super) pending: &'static str,
    pub(super) footer: Vec<&'static str>,
    /// How long after the last frame this one is asked for, and whether it is forced.
    pub(super) since_last_ms: Option<u64>,
    pub(super) force: bool,
    pub(super) expected_frame: Option<&'static str>,
    /// The footer on screen and the rows still waiting after the frame.
    pub(super) expected_drawn: Vec<&'static str>,
    pub(super) expected_pending: &'static str,
}

pub(super) struct LiveBurstTestCase {
    pub(super) description: &'static str,
    pub(super) results: usize,
    /// How far apart the results arrive.
    pub(super) step_micros: u64,
    pub(super) expected_max_frames: usize,
    pub(super) expected_max_bytes: usize,
}
