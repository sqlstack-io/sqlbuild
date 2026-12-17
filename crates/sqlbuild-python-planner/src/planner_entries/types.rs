//! Public traits and type aliases of planner entries.

use pyo3::prelude::{Bound, PyAny};

/// Each clone phase name with its seconds, in the order the phases ran.
pub type PhaseTimings = Vec<(String, f64)>;

/// A database (None for the connection's default) and schema.
pub type SchemaLocation = (Option<String>, Option<String>);

/// The project configuration and the local configuration.
pub type ProjectConfigs<'a, 'py> = (&'a Bound<'py, PyAny>, &'a Bound<'py, PyAny>);
