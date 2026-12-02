//! Values a location's runtime keeps between requests.

use pyo3::prelude::{Bound, PyAny};
use sqlbuild_orchestration::platform::models::PublishedGeneration;

/// The discovered inputs and `CompiledProjectPhaseResult` of the project a location last published.
pub(crate) type HeldProject<'py> = (Bound<'py, PyAny>, Bound<'py, PyAny>);

/// A publication, the project it compiled, and the target's local database files, which its file copy leaves out.
pub(crate) type PublishedLocation<'py> = (PublishedGeneration, HeldProject<'py>, Vec<String>);
