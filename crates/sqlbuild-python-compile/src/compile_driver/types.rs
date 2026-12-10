//! Public traits and type aliases of compile driver.

use crate::compile_driver::models::CommandOutcome;
use pyo3::prelude::Bound;
use pyo3::prelude::PyAny;
use sqlbuild_core::cli_text::models::{NamedWarehouseText, WarehousePlacement};

/// One compile's outcome, input reads and artifact writes, before it is stored and printed.
pub type PhasesOutcome<'py> = (CommandOutcome<'py>, Bound<'py, PyAny>, Bound<'py, PyAny>);

/// Pipeline result fields by name.
pub type PipelineFields<'py> = Vec<(&'static str, pyo3::Bound<'py, pyo3::PyAny>)>;
/// A named job's warehouse name, and the warehouse its nodes run on or why the name is not applied.
pub type NamedWarehouse = (String, WarehousePlacement);
/// The jobs whose models a build rebuilds, and each job with the warehouse its nodes run on.
pub type JobRunContext = (
    Vec<String>,
    Vec<NamedWarehouseText>,
    (Vec<(String, bool)>, Vec<(String, bool)>),
);
/// The `(database, schema)` SQLBuild keeps its own tables in.
pub type OwnTableLocation<'py> = (Bound<'py, PyAny>, Bound<'py, PyAny>);
