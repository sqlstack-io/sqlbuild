//! Behaviour of the natively hosted macro records.

use pyo3::IntoPyObjectExt;
use pyo3::prelude::{Bound, Py, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods, PyListMethods, PyTuple, PyTupleMethods};

use crate::bindings::_helpers::record_behaviours::compiled::compile_input_error;
use sqlbuild_analysis::sql_macros::constants::MACRO_COLUMNS_CODE;
use sqlbuild_python_base::boundary::main::call_argument::call_argument;
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;
use sqlbuild_python_front::render::main::declarations::constant_declaration_sql::constant_declaration_sql;
use sqlbuild_python_front::render::main::declarations::render_enum_member_value::render_enum_member_value;
use sqlbuild_python_front::render::models::NativeMacroExpansion;

/// The parameter name through which a macro receives its context.
const MACRO_CONTEXT_PARAMETER_NAME: &str = "ctx";
/// Parameter kinds that can receive the context positionally.
const POSITIONAL_KINDS: [&str; 2] = ["POSITIONAL_ONLY", "POSITIONAL_OR_KEYWORD"];
/// `ctx.columns` keywords and the target kind each names.
const COLUMNS_KEYWORDS: [(&str, &str); 2] = [("source", "source"), ("ref", "model")];

/// `LoadedMacro.injects_context`: whether the first positional parameter is the macro context.
pub(crate) fn macro_injects_context(instance: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    let py: Python<'_> = instance.py();
    let inspect: Bound<'_, PyAny> = py.import("inspect")?.into_any();
    let parameters: Bound<'_, PyTuple> = PyTuple::new(
        py,
        native_field(&inspect, "signature")?
            .call1((native_field(instance, "function")?,))?
            .getattr("parameters")?
            .call_method0("values")?
            .try_iter()?
            .collect::<PyResult<Vec<Bound<'_, PyAny>>>>()?,
    )?;
    let Ok(first) = parameters.get_item(0) else {
        return false.into_py_any(py);
    };
    let kind: Bound<'_, PyAny> = native_field(&first, "kind")?;
    let mut positional: bool = false;
    for name in POSITIONAL_KINDS {
        positional |= kind.eq(native_field(&inspect, "Parameter")?.getattr(name)?)?;
    }
    let named: bool = native_field(&first, "name")?.eq(MACRO_CONTEXT_PARAMETER_NAME)?;
    (positional && named).into_py_any(py)
}

/// `MacroContext.render_constant(name)`: one visible constant as an adapter-safe SQL value.
pub(crate) fn context_render_constant(
    instance: &Bound<'_, PyAny>,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<Py<PyAny>> {
    let py: Python<'_> = instance.py();
    let name: Bound<'_, PyAny> = call_argument((args, kwargs), "name", 0)?;
    let value_renderer: Bound<'_, PyAny> = native_field(instance, "_value_renderer")?;
    if value_renderer.is_none() {
        return Err(compile_input_error(
            py,
            "Constant SQL rendering is available only during a project macro invocation",
        )?);
    }
    let _ = native_field(instance, "constants")?.get_item(&name)?;
    let declaration: Bound<'_, PyAny> =
        native_field(instance, "_constant_declarations")?.call_method1("get", (&name,))?;
    if declaration.is_none() {
        return Err(compile_input_error(
            py,
            "Constant SQL rendering requires a declaration resolved for this macro invocation",
        )?);
    }
    constant_declaration_sql(
        &declaration,
        &value_renderer,
        (&native_field(instance, "_collection_rendering")?, None),
    )?
    .into_py_any(py)
}

/// `MacroContext.render_enum_member(*, enum_name, member_name)`: one member as a SQL literal.
pub(crate) fn context_render_enum_member(
    instance: &Bound<'_, PyAny>,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<Py<PyAny>> {
    if !args.is_empty() {
        return Err(pyo3::exceptions::PyTypeError::new_err(
            "render_enum_member() takes keyword arguments enum_name and member_name only",
        ));
    }
    let enum_name: Bound<'_, PyAny> = call_argument((args, kwargs), "enum_name", 0)?;
    let member_name: Bound<'_, PyAny> = call_argument((args, kwargs), "member_name", 1)?;
    let value: Bound<'_, PyAny> = native_field(instance, "enums")?
        .get_item(enum_name)?
        .get_item(member_name)?;
    render_enum_member_value(&value)?.into_py_any(instance.py())
}

/// `MacroContext.columns(*, source=...)` or `(*, ref=...)`: declared `(name, type)` pairs.
pub(crate) fn context_columns(
    instance: &Bound<'_, PyAny>,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<Py<PyAny>> {
    let py: Python<'_> = instance.py();
    let target: Option<(&str, String)> = match kwargs {
        Some(kwargs) if args.is_empty() && kwargs.len() == 1 => {
            let (key, value): (String, Bound<'_, PyAny>) = kwargs.items().get_item(0)?.extract()?;
            let kind: Option<&str> = COLUMNS_KEYWORDS
                .iter()
                .find(|(keyword, _)| *keyword == key)
                .map(|(_, kind)| *kind);
            kind.zip(value.extract::<String>().ok())
        }
        _ => None,
    };
    let Some((kind, name)) = target else {
        return Err(pyo3::exceptions::PyTypeError::new_err(
            "columns() takes one keyword argument, source='<name>' or ref='<model>'",
        ));
    };
    let expansion: Bound<'_, PyAny> = native_field(instance, "_expansion")?;
    if expansion.is_none() {
        return Err(new_error(
            py,
            ErrorId::CompileInput,
            "ctx.columns is available only during a project macro invocation",
            (
                Some(MACRO_COLUMNS_CODE),
                Some("call ctx.columns from a project macro while compiling the project"),
            ),
        ));
    }
    let expansion: Bound<'_, NativeMacroExpansion> = expansion.cast_into()?;
    expansion
        .borrow()
        .declared_columns(py, (kind, &name))?
        .into_py_any(py)
}
