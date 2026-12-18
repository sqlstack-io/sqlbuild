//! The `#[python_entry]` attribute that writes a binding function's Python entry point.

#![forbid(unsafe_code)]

mod entry;

use proc_macro::TokenStream;

/// Add the Python entry point `<function>_entry`; `entry::models::EntryKind` lists the forms.
#[proc_macro_attribute]
pub fn python_entry(attribute: TokenStream, item: TokenStream) -> TokenStream {
    crate::entry::main::expand_entry::expand_entry(attribute, item)
}
