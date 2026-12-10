//! Refuse placeholders a command selected to run while it cannot discover them.

use std::sync::PoisonError;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::construct::new_plain_error::new_plain_error;
use sqlbuild_python_base::records::types::ErrorId;

use crate::declared_targets::main::off_target::off_target;
use crate::discovered_sets::_helpers::state::SOURCE;
use crate::discovered_sets::models::DiscoverySource;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// Refuse to run a `for_each` asset among `selected` names on `project`'s target that compiled as its placeholder because no discovery ran.
pub fn refuse_publish_only_placeholders(
    inputs: &Bound<'_, PyAny>,
    selected: &Bound<'_, PyAny>,
    project: &Bound<'_, PyAny>,
) -> PyResult<()> {
    let target: Option<String> = native_field(project, "effective_target_name")?.extract()?;
    let target: Option<&str> = target.as_deref();
    let outside_location: bool = matches!(
        *SOURCE.lock().unwrap_or_else(PoisonError::into_inner),
        None | Some(DiscoverySource::Placeholders)
    );
    if !outside_location {
        return Ok(());
    }
    for asset in native_field(inputs, "asset_functions")?.try_iter()? {
        let asset: Bound<'_, PyAny> = asset?;
        let discovered: Bound<'_, PyAny> = native_field(&asset, "discovered")?;
        if discovered.is_none()
            || !discovered.get_item("placeholder")?.is_truthy()?
            || !selected.contains(native_field(&asset, "name")?)?
        {
            continue;
        }
        let targets: Vec<String> = native_field(&asset, "targets")?.extract()?;
        if off_target(&targets, target) {
            continue;
        }
        let asset: String = discovered.get_item("asset")?.extract()?;
        return Err(new_plain_error(
            inputs.py(),
            ErrorId::PlannerInput,
            &format!(
                "{asset} is discovered at publish; run it from a location or `sqb dev`, or pass --discover"
            ),
        ));
    }
    Ok(())
}
