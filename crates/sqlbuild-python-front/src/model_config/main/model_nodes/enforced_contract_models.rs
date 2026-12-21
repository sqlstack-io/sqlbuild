//! The models whose layered config sets `contract enforced`.

use std::collections::HashSet;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::PyStringMethods;
use sqlbuild_model_config::config_values::main::config_entry::config_entry;
use sqlbuild_model_config::model_validation::constants::ENFORCED_CONTRACT;
use sqlbuild_model_config::types::AuthoredNode;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::model_config::_helpers::config::config_nodes::is_text_node;
use crate::model_config::_helpers::model_nodes::layered_models::each_layered_model;
use crate::model_config::constants::CONTRACT_KEY;

/// `str(relative_path)` of each model file in `inputs` whose layered config sets `contract enforced`.
pub fn enforced_contract_models(inputs: &Bound<'_, PyAny>) -> PyResult<HashSet<String>> {
    let mut enforced: HashSet<String> = HashSet::new();
    each_layered_model(inputs, &mut |model_file, values| {
        let enforces: bool = config_entry(values, CONTRACT_KEY)
            .filter(|contract| is_text_node(contract))
            .and_then(|contract| contract.with_text(|text| text == ENFORCED_CONTRACT))
            .unwrap_or(false);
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
