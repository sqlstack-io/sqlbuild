//! A selector token, parsed.

use crate::selector::constants::{JOB_GROUP_KIND, JOB_KIND, JOBPATH_KIND, NAME_KIND};
use crate::selector::errors::SelectorError;

/// One parsed selector token: `kind:value` (kind `name` when bare) or `start~end`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParsedSelector {
    Kind {
        kind: String,
        value: String,
        upstream: bool,
        downstream: bool,
    },
    Path {
        start: String,
        end: String,
        upstream: bool,
        downstream: bool,
    },
}

impl ParsedSelector {
    /// Whether this selects whole jobs: `job:<name>`, `job_group:<name>`, `jobpath:<path>`, or a bare name that `only_a_job` says names only a job, without expansion.
    pub fn selects_whole_job(&self, only_a_job: impl Fn(&str) -> bool) -> bool {
        match self {
            Self::Kind {
                kind,
                value,
                upstream: false,
                downstream: false,
            } => {
                kind == JOB_KIND
                    || kind == JOB_GROUP_KIND
                    || kind == JOBPATH_KIND
                    || (kind == NAME_KIND && only_a_job(value))
            }
            _ => false,
        }
    }
}

/// One whitespace-separated token of a selection, which `sqb` unions with the others, and its comma parts, which it
/// intersects. Offsets are bytes into the selection text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionToken {
    pub start: usize,
    pub end: usize,
    pub parts: Vec<SelectionPart>,
}

/// One comma part of a token, parsed or refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionPart {
    pub start: usize,
    pub end: usize,
    pub parsed: Result<ParsedSelector, SelectorError>,
}
