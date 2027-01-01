//! Shapes the compile driver hands to the load assembly.

use pyo3::prelude::{Bound, PyAny};
use sqlbuild_load::loads::models::LoadDeclaration;

/// One declared load: the sources file that declares it, its place in the file's `loads:` (`None` for a `load:`), and its declaration.
pub type DiscoveredLoad<'py> = (Bound<'py, PyAny>, Option<usize>, LoadDeclaration);
