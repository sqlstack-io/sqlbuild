//! Register the sql document functions and classes.

use crate::rules::_helpers::sql::sql_document::SqlDocument;
use crate::rules::_helpers::sql::sql_document::SqlTreeNode;
use crate::rules::_helpers::sql::sql_rules::run_planned_sql_rules_keywords_entry;
use crate::rules::main::sql::format_redundant_fixture_nulls::format_redundant_fixture_nulls_entry;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the sql document functions and classes.
pub fn register_sql_document(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(format_redundant_fixture_nulls_entry, module)?,
            wrap_pyfunction!(run_planned_sql_rules_keywords_entry, module)?,
        ],
    )?;
    module.add_class::<SqlDocument>()?;
    module.add_class::<SqlTreeNode>()?;
    Ok(())
}
