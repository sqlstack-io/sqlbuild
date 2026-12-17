//! The `#[python_entry]` attribute: a binding function's Python entry point and its registration
//! in `sqlbuild._native`.

#![forbid(unsafe_code)]

mod entry;

use proc_macro::TokenStream;

/// Expose the function to Python and register it in `sqlbuild._native`.
///
/// - `#[python_entry]` on a `#[pyfunction]` registers it as it is.
/// - `#[python_entry("name", keywords = SPEC)]` adds a `name(**options)` entry that accepts the
///   keyword names `SPEC` lists through `KeywordArguments::read` and calls the function.
/// - `#[python_entry("name", request)]` adds a `name(**options)` entry that reads its arguments
///   through `Request::new` and calls the function.
/// - `#[python_entry("name", signature = (...))]` adds an entry with that PyO3 signature that
///   passes its parameters to the function.
///
/// Keyword entries pass the function a `Python` parameter as `py` and its `KeywordArguments` or
/// `Request` parameter as the keywords, named after that parameter. The function itself stays
/// ordinary Rust that other Rust code may call.
#[proc_macro_attribute]
pub fn python_entry(attribute: TokenStream, item: TokenStream) -> TokenStream {
    entry::main::expand_entry::expand_entry(attribute.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
