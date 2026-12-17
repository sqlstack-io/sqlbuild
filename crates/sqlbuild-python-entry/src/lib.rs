//! The `#[python_entry]` attribute that exposes binding functions in `sqlbuild._native`.

#![forbid(unsafe_code)]

mod entry;

use proc_macro::TokenStream;

/// Expose the function in `sqlbuild._native`; `entry::models::EntryKind` lists the forms.
#[proc_macro_attribute]
pub fn python_entry(attribute: TokenStream, item: TokenStream) -> TokenStream {
    crate::entry::main::expand_entry::expand_entry(attribute, item)
}
