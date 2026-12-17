//! Register the dsl headers functions and classes.

use crate::rules::_helpers::checking::dsl_headers::format_native_headers;
use crate::rules::_helpers::checking::dsl_headers::lint_native_headers;
use crate::rules::_helpers::checking::dsl_headers::measurement_body_ranges;
use crate::rules::_helpers::checking::dsl_headers::reject_unparseable_header_rewrites;
use crate::rules::_helpers::checking::dsl_headers::safe_format_files;
use crate::rules::_helpers::checking::dsl_headers::scan_headers;
use crate::rules::_helpers::checking::dsl_headers::sql_body_ranges;
use crate::rules::_helpers::checking::rows::build_rules_request_keywords_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the dsl headers functions and classes.
pub fn register_dsl_headers(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            build_rules_request_keywords_entry,
            scan_headers,
            sql_body_ranges,
            measurement_body_ranges,
            lint_native_headers,
            format_native_headers,
            safe_format_files,
            reject_unparseable_header_rewrites
        ]
    );
    Ok(())
}
