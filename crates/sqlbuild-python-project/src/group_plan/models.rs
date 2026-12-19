//! What the members of one group plan share.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use sqlbuild_analysis::python_selection::models::PythonSelectionGraph;
use sqlbuild_analysis::python_selection::types::JobResolutions;

use uuid::Uuid;

use crate::references::types::ExecutionGates;

/// The work a group plan's members share, each piece kept under the identity of the native project graph it was computed from, so a member planned from another compiled project computes its own.
#[derive(Debug, Default)]
pub(crate) struct JobGroupShared {
    /// Each job selection resolved on a graph and the Python nodes it was resolved with.
    pub(crate) job_resolutions: Vec<(Uuid, PythonSelectionGraph, Rc<RefCell<JobResolutions>>)>,
    /// Each project's attached-audit gate and hook-read edges, by its lineage graph.
    pub(crate) gate_edges: Vec<(Uuid, Rc<ExecutionGates>)>,
    /// Other shared work, each a Rust value holding what identifies it; the only Python objects it holds are plan keys, immutable values that run no Python code when released.
    pub(crate) held: Vec<Rc<dyn Any>>,
}
