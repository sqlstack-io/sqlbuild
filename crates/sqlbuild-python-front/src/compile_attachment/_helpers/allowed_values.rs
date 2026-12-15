//! Effective variable values must be ones their project declaration allows.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods, PyString};
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;

/// Fail when a variable's effective value is outside the values its declaration allows.
pub(crate) fn reject_disallowed_values<'py>(
    project_config: &Bound<'py, PyAny>,
    effective_vars: &Bound<'py, PyAny>,
) -> PyResult<()> {
    let py: Python<'py> = project_config.py();
    let declarations: Bound<'py, PyDict> =
        native_field(project_config, "var_declarations")?.cast_into()?;
    let values: &Bound<'py, PyDict> = effective_vars.cast()?;
    for (name, declaration) in declarations.iter() {
        let allowed: Bound<'py, PyAny> = declaration.get_item("allowed")?;
        let Some(value) = values.get_item(&name)? else {
            continue;
        };
        if allowed.is_none() || (value.is_instance_of::<PyString>() && allowed.contains(&value)?) {
            continue;
        }
        return Err(disallowed(py, &name, &allowed)?);
    }
    Ok(())
}

/// The error naming the variable and its allowed values, never the value, which may be a secret.
fn disallowed<'py>(
    py: Python<'py>,
    name: &Bound<'py, PyAny>,
    allowed: &Bound<'py, PyAny>,
) -> PyResult<PyErr> {
    let listed: Vec<String> = allowed
        .try_iter()?
        .map(|item| Ok(item?.repr()?.to_string()))
        .collect::<PyResult<_>>()?;
    let help: String = format!(
        "set '{name}' to one of those values, or add the value to allowed in [vars.{name}] in \
         sqlbuild_project.toml"
    );
    Ok(new_error(
        py,
        ErrorId::CompileInput,
        &format!(
            "variable '{name}' is set to a value that is not one of its allowed values: {}",
            listed.join(", ")
        ),
        (None, Some(&help)),
    ))
}
