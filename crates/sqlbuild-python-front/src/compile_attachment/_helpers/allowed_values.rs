//! Effective variable values must be of their declared default's type and ones their declaration allows.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::types::{PyBool, PyDict, PyDictMethods, PyFloat, PyInt, PyList, PyString, PyTuple};
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;

/// Fail when a variable's effective value is not of its declared default's type, or is outside the values its declaration allows.
pub(crate) fn reject_disallowed_values<'py>(
    project_config: &Bound<'py, PyAny>,
    effective_vars: &Bound<'py, PyAny>,
) -> PyResult<()> {
    let py: Python<'py> = project_config.py();
    let declarations: Bound<'py, PyDict> =
        native_field(project_config, "var_declarations")?.cast_into()?;
    let values: &Bound<'py, PyDict> = effective_vars.cast()?;
    for (name, declaration) in declarations.iter() {
        let Some(value) = values.get_item(&name)? else {
            continue;
        };
        let default: Bound<'py, PyAny> = declaration.get_item("default")?;
        let expected: Kind = Kind::of(&default);
        if !default.is_none() && !expected.admits(Kind::of(&value)) {
            return Err(mistyped(py, &name, expected.named(), &value)?);
        }
        let allowed: Bound<'py, PyAny> = declaration.get_item("allowed")?;
        if allowed.is_none() || allows(&allowed, &value)? {
            continue;
        }
        return Err(disallowed(py, &name, &allowed)?);
    }
    Ok(())
}

/// A variable value's type; a boolean is not an integer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Boolean,
    Integer,
    Decimal,
    Text,
    List,
    Table,
    Null,
}

impl Kind {
    fn of(value: &Bound<'_, PyAny>) -> Self {
        if value.is_instance_of::<PyBool>() {
            Self::Boolean
        } else if value.is_instance_of::<PyInt>() {
            Self::Integer
        } else if value.is_instance_of::<PyFloat>() {
            Self::Decimal
        } else if value.is_instance_of::<PyString>() {
            Self::Text
        } else if value.is_instance_of::<PyList>() || value.is_instance_of::<PyTuple>() {
            Self::List
        } else if value.is_instance_of::<PyDict>() {
            Self::Table
        } else {
            Self::Null
        }
    }

    /// The same type, or an integer where a decimal is expected.
    fn admits(self, actual: Self) -> bool {
        self == actual || (self == Self::Decimal && actual == Self::Integer)
    }

    fn named(self) -> &'static str {
        match self {
            Self::Boolean => "a boolean",
            Self::Integer => "an integer",
            Self::Decimal => "a decimal",
            Self::Text => "text",
            Self::List => "a list",
            Self::Table => "a table",
            Self::Null => "null",
        }
    }
}

/// An allowed value of a fitting type equals `value`, so `true` never matches `1`.
fn allows(allowed: &Bound<'_, PyAny>, value: &Bound<'_, PyAny>) -> PyResult<bool> {
    for item in allowed.try_iter()? {
        let item = item?;
        if Kind::of(&item).admits(Kind::of(value)) && item.eq(value)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The error naming the variable, the type its default sets and the value it was given.
fn mistyped<'py>(
    py: Python<'py>,
    name: &Bound<'py, PyAny>,
    expected: &str,
    value: &Bound<'py, PyAny>,
) -> PyResult<PyErr> {
    let help: String = format!(
        "set '{name}' to {expected}, or change its default in [vars.{name}] in sqlbuild_project.toml"
    );
    Ok(new_error(
        py,
        ErrorId::CompileInput,
        &format!(
            "variable '{name}' must be {expected}, as its default is, but is set to {}",
            value.repr()?
        ),
        (None, Some(&help)),
    ))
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
