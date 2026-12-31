//! Each sources file's loads as SQLLoad reads them, with the file that declares it.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_load::loads::models::LoadDeclaration;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::compile_driver::_helpers::loads::declaration;

/// Each declared load of `source_files`: the file, the load's place in its `loads:` (`None` for a `load:`) and its declaration, in file order.
pub fn discovered_loads<'py>(
    source_files: &Bound<'py, PyAny>,
) -> PyResult<Vec<(Bound<'py, PyAny>, Option<usize>, LoadDeclaration)>> {
    let mut loads: Vec<(Bound<'py, PyAny>, Option<usize>, LoadDeclaration)> = Vec::new();
    for file in source_files.try_iter()? {
        let file: Bound<'py, PyAny> = file?;
        for load in native_field(&file, "loads")?.try_iter()? {
            let load: Bound<'py, PyAny> = load?;
            let declared: LoadDeclaration = declaration(&file, &load)?;
            let position: Option<usize> = native_field(&load, "position")?.extract()?;
            loads.push((file.clone(), position, declared));
        }
    }
    Ok(loads)
}
