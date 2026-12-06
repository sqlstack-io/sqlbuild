//! The job selections the running group plan resolved on one graph.

use std::cell::RefCell;
use std::rc::Rc;

use sqlbuild_analysis::python_selection::models::PythonSelectionGraph;
use sqlbuild_analysis::python_selection::types::JobResolutions;

use crate::graph::models::NativeProjectGraph;
use crate::group_plan::_helpers::group_memo::GROUP_PLAN;

/// The job selections resolved so far on `graph` with the Python nodes `nodes` in the running group plan; a new memo outside one.
pub fn group_job_resolutions(
    graph: &NativeProjectGraph,
    nodes: &PythonSelectionGraph,
) -> Rc<RefCell<JobResolutions>> {
    GROUP_PLAN.with(|shared| {
        let mut shared = shared.borrow_mut();
        let Some(shared) = shared.as_mut() else {
            return Rc::default();
        };
        let held: Option<&Rc<RefCell<JobResolutions>>> = shared
            .job_resolutions
            .iter()
            .find(|(id, held, _)| *id == graph.id() && held == nodes)
            .map(|(_, _, resolved)| resolved);
        if let Some(resolved) = held {
            return Rc::clone(resolved);
        }
        let resolved: Rc<RefCell<JobResolutions>> = Rc::default();
        shared
            .job_resolutions
            .push((graph.id(), nodes.clone(), Rc::clone(&resolved)));
        resolved
    })
}
