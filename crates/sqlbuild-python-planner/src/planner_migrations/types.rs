//! Types of planner migrations.

use pyo3::prelude::{Bound, PyAny};
use uuid::Uuid;

/// A project's models in discovery order, those declaring `migrate_from`, and its lineage graph's identity.
pub(crate) type DiscoveredModels<'py> = (Vec<Bound<'py, PyAny>>, Vec<Bound<'py, PyAny>>, Uuid);
