//! Public constants of build progress.

use crate::build_progress::_helpers::getters::read_build_progress_callbacks;
use crate::build_progress::_helpers::getters::read_transient_line_coordinator;
use crate::build_progress::models::BuildProgressCallbacks;
use sqlbuild_python_base::build_progress::models::TransientLineCoordinator;
use sqlbuild_python_base::records::main::registry::class_of::class_of;
use sqlbuild_python_base::records::models::GetterEntry;

/// The getter readers of this module's native pyclasses.
pub const GETTERS: &[GetterEntry] = &[
    GetterEntry {
        class: class_of::<BuildProgressCallbacks>,
        read: read_build_progress_callbacks,
    },
    GetterEntry {
        class: class_of::<TransientLineCoordinator>,
        read: read_transient_line_coordinator,
    },
];

/// Planning messages that narrate a step of a phase, shown only with `--verbose` or `--debug`.
pub(crate) const PLANNING_DETAIL_PREFIXES: [&str; 3] = [
    "Inspecting cursor bounds",
    "Inspected cursor bounds",
    "Gathered cursor bounds",
];

/// The `result_metadata` key a load records how its tables moved their rows under.
pub(crate) const LOAD_ROUTE_KEY: &str = "route";
