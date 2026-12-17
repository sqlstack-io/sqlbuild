//! Register the envelopes functions and classes.

use crate::lifecycle_events::_helpers::envelopes::diagnostic_log_check;
use crate::lifecycle_events::_helpers::envelopes::invocation_sequence_check;
use crate::lifecycle_events::_helpers::envelopes::lifecycle_event_check;
use crate::lifecycle_events::_helpers::envelopes::producer_check;
use crate::lifecycle_events::_helpers::envelopes::run_bounds_check;
use crate::lifecycle_events::_helpers::envelopes::validated_operation_hook_fields;
use crate::lifecycle_events::_helpers::envelopes::validated_operation_metadata;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the envelopes functions and classes.
pub fn register_envelopes(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            lifecycle_event_check,
            invocation_sequence_check,
            diagnostic_log_check,
            run_bounds_check,
            validated_operation_metadata,
            validated_operation_hook_fields,
            producer_check
        ]
    );
    Ok(())
}
