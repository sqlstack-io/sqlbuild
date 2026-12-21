//! The `target/semantic.json` text of a compiled project, without writing it.

use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_python_front::discovery::main::sources::semantic_document::semantic_document;

use crate::manifest::_helpers::relations::semantic_relations;
use crate::manifest::_helpers::rows::project_rows;

/// The semantic document `sqb compile --manifest` writes for `project`, discovered as `discovered`; `None` when the project declares no semantics.
pub fn semantic_text(
    project: &Bound<'_, PyAny>,
    discovered: &Bound<'_, PyAny>,
) -> PyResult<Option<String>> {
    semantic_document(discovered, &semantic_relations(&project_rows(project)?))
}
