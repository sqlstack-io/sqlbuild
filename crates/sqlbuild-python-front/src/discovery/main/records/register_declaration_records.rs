//! Register the declaration records functions and classes.

use crate::discovery::main::records::discover_adapter_file::discover_adapter_file;
use crate::discovery::main::records::discover_audit_files::discover_audit_files;
use crate::discovery::main::records::discover_constant_files::discover_constant_files;
use crate::discovery::main::records::discover_enum_files::discover_enum_files;
use crate::discovery::main::records::discover_macro_files::discover_macro_files;
use crate::discovery::main::records::discover_model_schema_files::discover_model_schema_files;
use crate::discovery::main::records::discover_seed_files::discover_seed_files;
use crate::discovery::main::records::discover_sql_function_files::discover_sql_function_files;
use crate::discovery::main::records::discover_sql_hook_files::discover_sql_hook_files;
use crate::discovery::main::records::retained_discovery_session::retained_discovery_session;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the declaration records functions and classes.
pub fn register_declaration_records(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            discover_enum_files,
            discover_constant_files,
            discover_model_schema_files,
            discover_sql_function_files,
            discover_sql_hook_files,
            discover_audit_files,
            discover_macro_files,
            discover_seed_files,
            discover_adapter_file,
            retained_discovery_session
        ]
    );
    Ok(())
}
