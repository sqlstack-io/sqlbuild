//! A planned audit's measurement thresholds, read from its Python record.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_analysis::auditing::models::{ThresholdBound, Thresholds};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// One `MeasurementThresholds`, or `None`.
pub fn audit_thresholds(value: &Bound<'_, PyAny>) -> PyResult<Option<Thresholds>> {
    if value.is_none() {
        return Ok(None);
    }
    Ok(Some(Thresholds {
        warn: threshold_bound(&native_field(value, "warn")?)?,
        error: threshold_bound(&native_field(value, "error")?)?,
    }))
}

/// One `MeasurementThresholdBound`, or `None`.
fn threshold_bound(bound: &Bound<'_, PyAny>) -> PyResult<Option<ThresholdBound>> {
    if bound.is_none() {
        return Ok(None);
    }
    let operator: String = native_field(&native_field(bound, "operator")?, "value")?.extract()?;
    Ok(Some(match operator.as_str() {
        "below" => ThresholdBound::Below(native_field(bound, "limit")?.extract()?),
        "above" => ThresholdBound::Above(native_field(bound, "limit")?.extract()?),
        _ => ThresholdBound::Outside(
            native_field(bound, "lower")?.extract()?,
            native_field(bound, "upper")?.extract()?,
        ),
    }))
}
