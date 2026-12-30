//! The models whose layered config sets `contract enforced`.

use std::collections::HashSet;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods, PyString, PyStringMethods};
use sqlbuild_model_config::config_values::main::config_entry::config_entry;
use sqlbuild_model_config::model_validation::constants::ENFORCED_CONTRACT;
use sqlbuild_model_config::templates::models::TemplateOptions;
use sqlbuild_model_config::types::AuthoredNode;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::model_config::_helpers::config::config_nodes::is_text_node;
use crate::model_config::_helpers::config::config_templates::{
    TEMPLATE_OPEN_TOKEN, expand_config_templates,
};
use crate::model_config::_helpers::config::template_data::{
    MODEL_CONFIG_LABEL, RUN_TARGET_KEY, environment,
};
use crate::model_config::_helpers::model_nodes::layered_models::each_layered_model;
use crate::model_config::constants::CONTRACT_KEY;
use crate::model_config::main::config::record_reads::record_reads;
use crate::model_config::models::TemplateSources;

/// The paths of `inputs`' model files whose contract, templates expanded, is `enforced`.
pub fn enforced_contract_models(
    inputs: &Bound<'_, PyAny>,
    (vars, target_name): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
) -> PyResult<HashSet<String>> {
    let mut enforced: HashSet<String> = HashSet::new();
    each_layered_model(inputs, &mut |model_file, values| {
        let Some(text) = config_entry(values, CONTRACT_KEY)
            .filter(|contract| is_text_node(contract))
            .and_then(|contract| contract.with_text(str::to_owned))
        else {
            return Ok(());
        };
        let enforces: bool = if text.contains(TEMPLATE_OPEN_TOKEN) {
            expands_to_enforced(model_file, &text, (vars, target_name))?
        } else {
            text == ENFORCED_CONTRACT
        };
        if enforces {
            enforced.insert(
                native_field(model_file, "relative_path")?
                    .str()?
                    .to_cow()?
                    .into_owned(),
            );
        }
        Ok(())
    })?;
    Ok(enforced)
}

/// Whether `text` expands to `enforced` in the header's first template pass; a failed one is open.
fn expands_to_enforced(
    model_file: &Bound<'_, PyAny>,
    text: &str,
    (vars, target_name): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
) -> PyResult<bool> {
    let py = model_file.py();
    let context_values: Bound<'_, PyDict> = PyDict::new(py);
    context_values.set_item(RUN_TARGET_KEY, target_name)?;
    let (value, reads) = expand_config_templates(
        py,
        PyString::new(py, text).as_any(),
        TemplateSources(
            vars.cast::<PyDict>()?.clone(),
            environment(py)?,
            context_values,
        ),
        (
            TemplateOptions {
                allow_context: true,
                preserve_context_tokens: false,
                preserve_unknown_context: true,
                keep_literal_templates: true,
            },
            MODEL_CONFIG_LABEL,
        ),
    )?;
    record_reads(py, reads.iter().map(|(kind, name)| (*kind, name.as_str())))?;
    match value {
        Ok(expanded) => expanded.eq(ENFORCED_CONTRACT),
        Err(_template_error) => Ok(false),
    }
}
