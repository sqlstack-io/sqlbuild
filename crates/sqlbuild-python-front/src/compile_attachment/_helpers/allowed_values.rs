//! Effective variable values must be of their declared default's type and ones their declaration allows.

use crate::compile_attachment::constants::{TEMPLATE_OPEN, UNCHECKED_DECLARATION};
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::types::{
    PyBool, PyDict, PyDictMethods, PyFloat, PyInt, PyList, PyString, PyStringMethods, PyTuple,
};
use sqlbuild_python_base::boundary::main::json_value_to_python::json_value_to_python;
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;

/// Read templated text as its default's type, then refuse a wrong type or value unless unchecked.
pub(crate) fn typed_values<'py>(
    project_config: &Bound<'py, PyAny>,
    raw_vars: &Bound<'py, PyDict>,
    effective_vars: &Bound<'py, PyAny>,
) -> PyResult<()> {
    let py: Python<'py> = project_config.py();
    let declarations: Bound<'py, PyDict> =
        native_field(project_config, "var_declarations")?.cast_into()?;
    let values: &Bound<'py, PyDict> = effective_vars.cast()?;
    for (name, declaration) in declarations.iter() {
        let Some(mut value) = values.get_item(&name)? else {
            continue;
        };
        let default: Bound<'py, PyAny> = declaration.get_item("default")?;
        let expected: Kind = Kind::of(&default);
        if !default.is_none()
            && expanded_text(raw_vars.get_item(&name)?.as_ref(), &value)?
            && let Some(read) = read_as(expected, &value)?
        {
            values.set_item(&name, &read)?;
            value = read;
        }
        if declaration
            .cast::<PyDict>()?
            .get_item(UNCHECKED_DECLARATION)?
            .is_some()
        {
            continue;
        }
        if !default.is_none() && !expected.admits(Kind::of(&value)) {
            return Err(mistyped(py, &name, expected.named(), &value)?);
        }
        let allowed: Bound<'py, PyAny> = declaration.get_item("allowed")?;
        if allowed.is_none() || allows(&allowed, &value)? {
            continue;
        }
        return Err(disallowed(py, &name, &allowed, &value)?);
    }
    Ok(())
}

/// Whether `value` is text a template in its raw value expanded to, such as `${ENV:LOOKBACK_DAYS}`.
fn expanded_text(raw: Option<&Bound<'_, PyAny>>, value: &Bound<'_, PyAny>) -> PyResult<bool> {
    let Some(raw) = raw.filter(|raw| raw.is_instance_of::<PyString>()) else {
        return Ok(false);
    };
    Ok(value.is_instance_of::<PyString>()
        && raw.cast::<PyString>()?.to_str()?.contains(TEMPLATE_OPEN))
}

/// `text` read as JSON, as `--vars KEY=VALUE` reads it, when that gives a value of the `expected` type.
fn read_as<'py>(expected: Kind, text: &Bound<'py, PyAny>) -> PyResult<Option<Bound<'py, PyAny>>> {
    if expected == Kind::Text {
        return Ok(None);
    }
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text.cast::<PyString>()?.to_str()?)
    else {
        return Ok(None);
    };
    let read: Bound<'py, PyAny> = json_value_to_python(text.py(), &json)?;
    Ok(expected.admits(Kind::of(&read)).then_some(read))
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

/// The error naming the variable, the value it was given and its allowed values.
fn disallowed<'py>(
    py: Python<'py>,
    name: &Bound<'py, PyAny>,
    allowed: &Bound<'py, PyAny>,
    value: &Bound<'py, PyAny>,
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
            "variable '{name}' is set to {}, which is not one of its allowed values: {}",
            value.repr()?,
            listed.join(", ")
        ),
        (None, Some(&help)),
    ))
}
