//! Values a location's runtime keeps between requests.

use std::collections::BTreeMap;

use pyo3::prelude::{Bound, PyAny};
use sqlbuild_orchestration::platform::models::PublishedGeneration;

/// The discovered inputs and `CompiledProjectPhaseResult` of the project a location last published.
pub(crate) type HeldProject<'py> = (Bound<'py, PyAny>, Bound<'py, PyAny>);

/// A publication, the project it compiled, and the target's local database files, which its file copy leaves out.
pub(crate) type PublishedLocation<'py> = (PublishedGeneration, HeldProject<'py>, Vec<String>);

/// The project a runtime that has published nothing compiled for a published generation's plans, or `None` in it when that project failed to compile.
pub(crate) type PlannedProject<'py> = Option<(i64, Option<HeldProject<'py>>)>;

/// Each node's direct upstream keys in the project a published generation's plans use, kept for the generation they were read for until the runtime publishes again.
pub(crate) type PlanUpstream = Option<(i64, BTreeMap<String, Vec<String>>)>;
