//! The registration of one Python entry point in `sqlbuild._native`.

use proc_macro2::{Ident, TokenStream};
use quote::quote;

/// Submit the `#[pyfunction]` named `function` to the entries `sqlbuild._native` registers.
pub(crate) fn registration(function: &Ident) -> TokenStream {
    quote! {
        ::sqlbuild_python_base::inventory::submit! {
            ::sqlbuild_python_base::boundary::models::PythonEntry(|module| {
                ::pyo3::prelude::PyModuleMethods::add_function(
                    module,
                    ::pyo3::wrap_pyfunction!(#function, module)?,
                )
            })
        }
    }
}
