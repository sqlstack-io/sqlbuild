//! One project var value as interpolated text; structured values are rejected.

use crate::authored_values::_helpers::project_vars::preview_json;
use crate::authored_values::_helpers::project_vars::shared_input_error;
use crate::authored_values::constants::MAX_DECIMAL_DIGITS;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt, PyList, PyString, PyTypeMethods};

/// One project var value as interpolated text; structured values are rejected.
pub fn project_var_text(value: &Bound<'_, PyAny>, label: &str) -> PyResult<String> {
    let py: Python<'_> = value.py();
    if value.is_none() {
        return Ok(String::new());
    }
    if value.is_instance_of::<PyBool>() {
        return Ok(if value.is_truthy()? { "true" } else { "false" }.to_owned());
    }
    if value.is_instance_of::<PyString>() || value.is_instance_of::<PyInt>() {
        return value.str()?.extract();
    }
    if value.is_instance_of::<PyFloat>() {
        let number: f64 = value.extract()?;
        if !number.is_finite() {
            return value.str()?.extract();
        }
        // The shortest digits that read back as the value, never in exponent form, so the
        // warehouse reads `0.000001` as the decimal it is rather than as a double. Past 38
        // digits no warehouse decimal holds it, so it keeps the exponent form.
        let plain: String = number.to_string();
        let plain: String = if plain.contains('.') {
            plain
        } else {
            format!("{plain}.0")
        };
        if plain.bytes().filter(u8::is_ascii_digit).count() > MAX_DECIMAL_DIGITS {
            return value.str()?.extract();
        }
        return Ok(plain);
    }
    let structure: Option<&str> = if value.is_instance_of::<PyDict>() {
        Some("an object")
    } else if value.is_instance_of::<PyList>() {
        Some("an array")
    } else {
        None
    };
    let message: String = match structure {
        Some(structure) => format!(
            "{label} is {structure} and cannot be interpolated as text: {}. Use a macro to \
             consume structured vars.",
            preview_json(value)?
        ),
        None => format!(
            "{label} has unsupported type {} and cannot be interpolated as text",
            value.get_type().name()?.repr()?
        ),
    };
    Err(shared_input_error(py, message))
}
