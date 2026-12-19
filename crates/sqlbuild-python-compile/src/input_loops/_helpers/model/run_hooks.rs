//! Expand target-selected project hooks once, with the project file as their scope.

use crate::input_loops::_helpers::model::model_loop::{LoopContext, compile_error};
use crate::input_loops::_helpers::model::model_loop_hooks::{
    ExpandedHooks, HookModel, expanded_hooks,
};
use crate::input_loops::_helpers::model_loop::model_loop_python_hooks::HookSignatures;
use crate::input_loops::_helpers::model_loop::model_loop_visibility::{
    ModelVisibility, VisibilityModel,
};
use crate::input_loops::models::NativeModelLoop;
use pyo3::prelude::{Bound, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods, PyList, PyListMethods, PyTuple};
use sqlbuild_python_front::sqltext::main::authored_value_to_python::authored_value_to_python;
use sqlbuild_sqltext::compiler::main::model_header_single_parsing::parse_one;
use sqlbuild_sqltext::compiler::models::AuthoredValue;

pub(crate) fn expand_run_hooks<'py>(
    model_loop: &NativeModelLoop,
    context: &LoopContext<'_, 'py>,
    hooks: &Bound<'py, PyDict>,
    visibility: &ModelVisibility<'py>,
) -> PyResult<ExpandedHooks<'py>> {
    let py = hooks.py();
    let fields = [("pre_run", "pre_hooks"), ("post_run", "post_hooks")];
    let values = PyDict::new(py);
    for (phase, key) in fields {
        let Some(items) = hooks.get_item(phase)? else {
            continue;
        };
        let entries = PyList::empty(py);
        for (index, item) in items.extract::<Vec<String>>()?.iter().enumerate() {
            let (parsed, _, error) = parse_one(&format!("{key} [{item}]"));
            let invalid = || {
                compile_error(
                    context.classes,
                    &format!(
                        "hooks.{phase}[{index}]: {}",
                        error.as_deref().unwrap_or("expected one typed hook")
                    ),
                    None,
                )
            };
            let Some(AuthoredValue::Map(map)) = parsed else {
                return Err(invalid());
            };
            let [(name, AuthoredValue::List(list))] = map.as_slice() else {
                return Err(invalid());
            };
            if name != key || list.len() != 1 {
                return Err(invalid());
            }
            entries.append(authored_value_to_python(py, &list[0])?)?;
        }
        values.set_item(key, entries)?;
    }
    let empty = PyTuple::empty(py);
    let file_path = &model_loop.project_config_path;
    let name = "sqlbuild_project.toml";
    let visible = visibility.for_model(
        context,
        &VisibilityModel {
            name,
            file_path,
            local: (empty.as_any(), empty.as_any()),
        },
    )?;
    let python =
        HookSignatures::default().checked(context, &values, &visible.consumer, (name, name))?;
    let model = HookModel {
        name,
        posix_path: name,
        relative_path: name,
        file_path,
        contents: "",
        authored_query: "",
        visible: &visible,
        visibility,
    };
    let mut expanded = expanded_hooks(model_loop, context, &values, &model)?;
    let result = PyDict::new(py);
    for (phase, key) in fields {
        if let Some(entries) = expanded.values.get_item(key)? {
            result.set_item(
                phase,
                PyTuple::new(py, entries.try_iter()?.collect::<PyResult<Vec<_>>>()?)?,
            )?;
        }
    }
    expanded.values = result;
    expanded.usages.extend(python);
    Ok(expanded)
}
