//! The `#[python_entry]` attribute that exposes binding functions in `sqlbuild._native`.

#![forbid(unsafe_code)]

mod entry;

use proc_macro::TokenStream;

/// Expose the function in `sqlbuild._native`; crates/README.md describes the entry forms.
#[proc_macro_attribute]
pub fn python_entry(attribute: TokenStream, item: TokenStream) -> TokenStream {
    entry::main::expand_entry::expand_entry(attribute.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
