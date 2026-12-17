//! Register the scalars functions and classes.

use crate::cursor::_helpers::scalars::floor_value;
use crate::cursor::_helpers::scalars::max_bound;
use crate::cursor::_helpers::scalars::min_bound;
use crate::cursor::_helpers::scalars::next_value;
use crate::cursor::_helpers::scalars::observed_end;
use crate::cursor::_helpers::scalars::sentinel_from_token;
use crate::cursor::_helpers::scalars::to_exclusive;
use crate::cursor::main::scalars::compare_values::compare_values;
use crate::cursor::main::scalars::end_override::end_override;
use crate::cursor::main::scalars::parse::parse;
use crate::cursor::main::scalars::render_value::render_value;
use crate::cursor::main::scalars::sentinel_to_token::sentinel_to_token;
use crate::cursor::main::scalars::to_inclusive::to_inclusive;
use crate::cursor::main::scalars::try_parse::try_parse;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the scalars functions and classes.
pub fn register_scalars(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            parse,
            try_parse,
            render_value,
            sentinel_to_token,
            sentinel_from_token,
            compare_values,
            max_bound,
            min_bound,
            floor_value,
            next_value,
            end_override,
            to_exclusive,
            to_inclusive,
            observed_end
        ]
    );
    Ok(())
}
