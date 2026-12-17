//! Expand one `#[python_entry]` attribute.

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote};
use syn::ItemFn;

use crate::entry::_helpers::entry_function::entry_function;
use crate::entry::_helpers::registration::registration;
use crate::entry::models::EntryKind;

/// The function `item` unchanged, the Python entry point `attribute` asks for and its registration.
pub(crate) fn expand_entry(
    attribute: proc_macro::TokenStream,
    item: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    expansion(attribute.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// [`expand_entry`] over `proc_macro2` tokens, or the error to report at the attribute.
fn expansion(attribute: TokenStream, item: TokenStream) -> syn::Result<TokenStream> {
    let kind: EntryKind = syn::parse2(attribute)?;
    let function: ItemFn = syn::parse2(item)?;
    if let EntryKind::Register = kind {
        let register: TokenStream = registration(&function.sig.ident);
        return Ok(quote! {
            #function
            #register
        });
    }
    let entry_name: Ident = format_ident!("__python_entry");
    let entry: TokenStream = entry_function(&function, &kind, &entry_name)?;
    let register: TokenStream = registration(&entry_name);
    Ok(quote! {
        #function
        const _: () = {
            #entry
            #register
        };
    })
}
