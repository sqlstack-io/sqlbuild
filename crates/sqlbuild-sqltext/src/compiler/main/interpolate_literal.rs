//! Project variables in string constants.

use crate::compiler::models::{InterpolatedSql, InterpolationFailure};
use crate::compiler::types::InterpolationHost;

/// Interpolate a string value before the adapter turns it into a quoted SQL literal.
pub fn interpolate_literal<H: InterpolationHost>(
    host: &H,
    value: &str,
    file_path: &str,
) -> Result<InterpolatedSql, InterpolationFailure> {
    crate::compiler::_helpers::sql_interpolation::substitution::interpolate(
        host, value, file_path, true,
    )
}
