//! Plain data of test and scenario run output: counts, the live footer, failures and the header.

use std::time::Instant;

use crate::run_output::_helpers::frames::cursor_to_line;
use crate::run_output::constants::{
    ERASE_LINE_END, ERASE_SCREEN_END, FRAME_INTERVAL, SYNC_BEGIN, SYNC_END,
};

/// How many items passed, failed, timed out and did not run, and how many there are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunCounts {
    pub pass: usize,
    pub fail: usize,
    pub timeout: usize,
    pub not_run: usize,
    pub total: usize,
}

impl RunCounts {
    /// Items with a result so far.
    #[must_use]
    pub fn done(&self) -> usize {
        self.pass + self.fail + self.timeout + self.not_run
    }

    /// Whether every item passed.
    #[must_use]
    pub fn all_passed(&self) -> bool {
        self.pass == self.total
    }
}

/// What the live footer shows while items run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProgressFooter {
    /// `Testing` or `Running scenarios`.
    pub verb: String,
    /// The plural noun of a heartbeat line: `tests` or `scenarios`.
    pub noun: String,
    pub counts: RunCounts,
    /// Items executing now.
    pub running: usize,
    /// Items that finished and wait for an earlier one before their row prints.
    pub held: usize,
    /// The item running longest, and for how many seconds.
    pub oldest: Option<(String, f64)>,
    pub elapsed: f64,
}

/// How one row of a failure's detail is styled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RowTone {
    /// Column names and other context, dimmed.
    #[default]
    Header,
    /// A row only the expected side has.
    Expected,
    /// A row only the actual side has.
    Actual,
    /// An error's own rows, such as an assertion's.
    Error,
    /// Plain text.
    Plain,
}

/// One row of a failure's detail, with a dim note after it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FailureRow {
    pub tone: RowTone,
    pub text: String,
    pub note: String,
}

/// One labelled part of a failure's detail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FailureField {
    /// The error: its code, message and help.
    Error {
        code: Option<String>,
        message: String,
        help: Option<String>,
    },
    /// A dim label in the type column, then text wrapped on whitespace.
    Labelled { label: String, text: String },
    /// Text under the label column that is never wrapped or cut, such as a path.
    Verbatim(String),
    /// Rows under the label column, such as a row diff.
    Rows(Vec<FailureRow>),
    /// A code frame: a source line with a caret under the column.
    Frame {
        line: i64,
        column: i64,
        width: i64,
        snippet: String,
    },
}

/// One failed item's detail in the `Failures:` section.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FailureEntry {
    /// The full name, never cut.
    pub name: String,
    /// `test, local, 5.45s`.
    pub meta: String,
    pub fields: Vec<FailureField>,
}

/// One cause that keeps items from running locally, as the header counts it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeaderCause {
    /// `fn:HASH`, or `project function`.
    pub label: String,
    pub count: usize,
    /// `SBL0008 · 12 models`.
    pub detail: String,
}

/// One `[N] reason  where` row of `--explain`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExplainRow {
    pub count: usize,
    pub reason: String,
    pub place: String,
}

/// The header before a run: how many items run where, and why some can't run locally.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunHeader {
    /// `Tests` or `Scenarios`.
    pub title: String,
    /// The singular and plural noun: `test`, `tests`.
    pub nouns: (String, String),
    pub selected: usize,
    pub local: usize,
    pub warehouse: usize,
    /// Items that can't run: under `--run-on local`, those DuckDB can't run.
    pub not_run: usize,
    /// Whether items that can't run locally are errors, as under `--run-on local`.
    pub local_only: bool,
    /// The causes, most items first.
    pub causes: Vec<HeaderCause>,
    /// The `[N] reason` rows, shown with `--explain`.
    pub explain: Vec<ExplainRow>,
}

/// The live area of a run on a terminal: the footer lines on screen, rows waiting to print above it, and the last frame's time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveArea {
    /// The footer lines on the terminal now; the cursor is at the end of the last one.
    pub drawn: Vec<String>,
    /// Finished rows that the next frame prints once, above the footer.
    pub pending: String,
    pub last_frame: Option<Instant>,
}

impl LiveArea {
    /// The text that brings the terminal to `footer` with the pending rows above it, the cursor at the end of its last line, or `None` when it already shows them or a frame is not due.
    #[must_use]
    pub fn frame(&mut self, footer: &[String], (now, force): (Instant, bool)) -> Option<String> {
        let due: bool = force
            || self
                .last_frame
                .is_none_or(|last| now.saturating_duration_since(last) >= FRAME_INTERVAL);
        if !due {
            return None;
        }
        let first_changed: usize = if self.pending.is_empty() {
            let unchanged: usize = self
                .drawn
                .iter()
                .zip(footer)
                .take_while(|(drawn, line)| drawn == line)
                .count();
            if unchanged == footer.len() && unchanged == self.drawn.len() {
                return None;
            }
            unchanged
        } else {
            0
        };
        let first_changed: usize = match footer.len() {
            0 => first_changed,
            len => first_changed.min(len - 1),
        };
        let mut text: String = String::from(SYNC_BEGIN);
        match first_changed == self.drawn.len() && first_changed > 0 {
            true => text.push('\n'),
            false => text.push_str(&cursor_to_line(self.drawn.len(), first_changed)),
        }
        if !self.pending.is_empty() {
            text.push_str(ERASE_SCREEN_END);
            text.push_str(&std::mem::take(&mut self.pending));
        }
        let lines: Vec<String> = footer[first_changed.min(footer.len())..]
            .iter()
            .map(|line| format!("{line}{ERASE_LINE_END}"))
            .collect();
        text.push_str(&lines.join("\n"));
        if footer.len() < self.drawn.len() || footer.is_empty() {
            text.push_str(ERASE_SCREEN_END);
        }
        text.push_str(SYNC_END);
        self.drawn = footer.to_vec();
        self.last_frame = Some(now);
        Some(text)
    }

    /// The text that erases the footer and prints the pending rows, leaving the cursor at the start of a line for other output.
    #[must_use]
    pub fn clear(&mut self) -> String {
        if self.drawn.is_empty() && self.pending.is_empty() {
            return String::new();
        }
        let mut text: String = String::from(SYNC_BEGIN);
        text.push_str(&cursor_to_line(self.drawn.len(), 0));
        text.push_str(ERASE_SCREEN_END);
        text.push_str(&std::mem::take(&mut self.pending));
        text.push_str(SYNC_END);
        self.drawn.clear();
        text
    }
}
