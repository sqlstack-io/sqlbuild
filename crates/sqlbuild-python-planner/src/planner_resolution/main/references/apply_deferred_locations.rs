//! Apply deferred locations.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::pyfunction;
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

pub fn apply_deferred_locations<'py>(
    model_locations: &Bound<'py, PyDict>,
    seed_locations: &Bound<'py, PyDict>,
    deferred_locations: &Bound<'py, PyDict>,
    selected_keys: &Bound<'py, PyAny>,
) -> PyResult<(Bound<'py, PyDict>, Bound<'py, PyDict>)> {
    let selected = selected_keys
        .try_iter()?
        .map(|key| native_field(&key?, "name")?.extract::<String>())
        .collect::<PyResult<std::collections::HashSet<_>>>()?;
    let models = model_locations.copy()?;
    let seeds = seed_locations.copy()?;
    for (name, target) in deferred_locations.iter() {
        if selected.contains(&name.extract::<String>()?) {
            continue;
        }
        if models.contains(&name)? {
            models.set_item(&name, &target)?;
        }
        if seeds.contains(&name)? {
            seeds.set_item(&name, &target)?;
        }
    }
    Ok((models, seeds))
}

/// The model and seed locations with unselected deferred relations applied.
#[pyfunction]
#[pyo3(name = "apply_deferred_locations", signature = (*, model_locations, seed_locations, deferred_locations, selected_keys))]
pub(crate) fn apply_deferred_locations_keywords<'py>(
    model_locations: &Bound<'py, PyDict>,
    seed_locations: &Bound<'py, PyDict>,
    deferred_locations: &Bound<'py, PyDict>,
    selected_keys: &Bound<'py, PyAny>,
) -> PyResult<(Bound<'py, PyDict>, Bound<'py, PyDict>)> {
    apply_deferred_locations(
        model_locations,
        seed_locations,
        deferred_locations,
        selected_keys,
    )
}
