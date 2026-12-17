//! The `#[pyfunction]` a keyword or signature entry adds in front of the binding function.

use proc_macro2::{Ident, TokenStream};
use quote::quote;
use syn::spanned::Spanned;
use syn::{Attribute, FnArg, GenericParam, ItemFn, Lifetime, Pat, Type};

use crate::entry::models::EntryKind;

/// The `#[pyfunction]` named `entry_name` that `kind` asks for in front of `function`.
pub(crate) fn entry_function(
    function: &ItemFn,
    kind: &EntryKind,
    entry_name: &Ident,
) -> syn::Result<TokenStream> {
    let target: &Ident = &function.sig.ident;
    let generics: &syn::Generics = &function.sig.generics;
    let output: &syn::ReturnType = &function.sig.output;
    let docs: Vec<&Attribute> = function
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("doc"))
        .collect();
    let header: TokenStream = quote! {
        #(#docs)*
        #[::pyo3::pyfunction]
    };
    match kind {
        EntryKind::Register => Ok(TokenStream::new()),
        EntryKind::Signature { name, signature } => {
            let inputs = &function.sig.inputs;
            let names: Vec<Ident> = function
                .sig
                .inputs
                .iter()
                .map(parameter_name)
                .collect::<syn::Result<_>>()?;
            Ok(quote! {
                #header
                #[pyo3(name = #name, signature = (#signature))]
                fn #entry_name #generics (#inputs) #output {
                    #target(#(#names),*)
                }
            })
        }
        EntryKind::Keywords { name, spec } => {
            let lifetime: Lifetime = entry_lifetime(generics);
            let (keywords, arguments) = if takes_parameter(function, "KeywordArguments") {
                let (keywords, arguments, _) = keyword_arguments(function, "KeywordArguments")?;
                (keywords, quote!(#(#arguments),*))
            } else {
                let keywords: Ident = Ident::new("options", proc_macro2::Span::call_site());
                let arguments: Vec<TokenStream> = function
                    .sig
                    .inputs
                    .iter()
                    .map(|input| match input {
                        FnArg::Typed(typed) => named_value(&typed.pat, &typed.ty, &keywords),
                        FnArg::Receiver(receiver) => Err(syn::Error::new(
                            receiver.span(),
                            "a Python entry takes plain named parameters",
                        )),
                    })
                    .collect::<syn::Result<_>>()?;
                (keywords, quote!(#(#arguments),*))
            };
            Ok(quote! {
                #header
                #[pyo3(name = #name, signature = (**#keywords))]
                fn #entry_name #generics (
                    py: ::pyo3::Python<#lifetime>,
                    #keywords: ::core::option::Option<::pyo3::Bound<#lifetime, ::pyo3::types::PyDict>>,
                ) #output {
                    let #keywords = ::sqlbuild_python_base::boundary::models::KeywordArguments::read(
                        py, #name, #keywords, #spec,
                    )?;
                    #target(#arguments)
                }
            })
        }
        EntryKind::Request { name } => {
            let (keywords, arguments, takes_py) = keyword_arguments(function, "Request")?;
            let lifetime: Lifetime = entry_lifetime(generics);
            let py: TokenStream = if takes_py {
                quote!(py: ::pyo3::Python<#lifetime>,)
            } else {
                TokenStream::new()
            };
            Ok(quote! {
                #header
                #[pyo3(name = #name, signature = (**#keywords))]
                fn #entry_name #generics (
                    #py
                    #keywords: ::core::option::Option<&::pyo3::Bound<#lifetime, ::pyo3::types::PyDict>>,
                ) #output {
                    let #keywords = ::sqlbuild_python_base::boundary::models::Request::new(#name, #keywords)?;
                    #target(#(#arguments),*)
                }
            })
        }
    }
}

/// Whether `function` takes a parameter of the type named `type_name`.
fn takes_parameter(function: &ItemFn, wanted: &str) -> bool {
    function.sig.inputs.iter().any(|input| {
        matches!(input, FnArg::Typed(typed) if type_name(&typed.ty).as_deref() == Some(wanted))
    })
}

/// The argument for the parameter `pattern: ty`, read from the keyword of the same name; a tuple
/// pattern reads each of its names.
fn named_value(pattern: &Pat, ty: &Type, keywords: &Ident) -> syn::Result<TokenStream> {
    match (pattern, ty) {
        (Pat::Tuple(patterns), Type::Tuple(types)) if patterns.elems.len() == types.elems.len() => {
            let values: Vec<TokenStream> = patterns
                .elems
                .iter()
                .zip(&types.elems)
                .map(|(pattern, ty)| named_value(pattern, ty, keywords))
                .collect::<syn::Result<_>>()?;
            Ok(quote!((#(#values,)*)))
        }
        (Pat::Ident(name), _) => {
            let key: String = name.ident.to_string().trim_start_matches('_').to_owned();
            match (ty, type_name(ty).as_deref()) {
                (Type::Reference(_), Some("Bound")) => Ok(quote!(&#keywords.value(#key)?)),
                (Type::Path(_), Some("Bound")) => Ok(quote!(#keywords.value(#key)?)),
                (Type::Path(_), Some("bool")) => Ok(quote!(#keywords.flag(#key)?)),
                (Type::Path(_), Some("Python")) => Ok(quote!(py)),
                _ => Err(syn::Error::new(
                    ty.span(),
                    "a keyword entry passes `Python` and reads `Bound`, `&Bound` and `bool` parameters by name",
                )),
            }
        }
        _ => Err(syn::Error::new(
            pattern.span(),
            "a keyword entry reads named parameters and tuples of them",
        )),
    }
}

/// The keywords parameter named after `function`'s `keywords_type` parameter, the arguments the
/// entry passes on, and whether `function` takes `py`.
fn keyword_arguments(
    function: &ItemFn,
    keywords_type: &str,
) -> syn::Result<(Ident, Vec<Ident>, bool)> {
    let mut keywords: Option<Ident> = None;
    let mut takes_py: bool = false;
    let mut arguments: Vec<Ident> = Vec::new();
    for input in &function.sig.inputs {
        let name: Ident = parameter_name(input)?;
        let FnArg::Typed(typed) = input else {
            unreachable!("parameter_name refuses receivers")
        };
        match type_name(&typed.ty).as_deref() {
            Some("Python") => {
                takes_py = true;
                arguments.push(Ident::new("py", name.span()));
            }
            Some(found) if found == keywords_type => {
                arguments.push(name.clone());
                keywords = Some(name);
            }
            _ => {
                return Err(syn::Error::new(
                    typed.ty.span(),
                    format!("a keyword entry passes only `Python` and `{keywords_type}` parameters"),
                ));
            }
        }
    }
    let keywords: Ident = keywords.ok_or_else(|| {
        syn::Error::new(
            function.sig.span(),
            format!("a keyword entry needs a `{keywords_type}` parameter"),
        )
    })?;
    Ok((keywords, arguments, takes_py))
}

fn parameter_name(input: &FnArg) -> syn::Result<Ident> {
    if let FnArg::Typed(typed) = input
        && let Pat::Ident(pattern) = typed.pat.as_ref()
    {
        return Ok(pattern.ident.clone());
    }
    Err(syn::Error::new(
        input.span(),
        "a Python entry takes plain named parameters",
    ))
}

fn type_name(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(path) => path.path.segments.last().map(|segment| segment.ident.to_string()),
        Type::Reference(reference) => type_name(&reference.elem),
        _ => None,
    }
}

/// The function's first lifetime parameter, or `'_`.
fn entry_lifetime(generics: &syn::Generics) -> Lifetime {
    generics
        .params
        .iter()
        .find_map(|parameter| match parameter {
            GenericParam::Lifetime(lifetime) => Some(lifetime.lifetime.clone()),
            _ => None,
        })
        .unwrap_or_else(|| Lifetime::new("'_", proc_macro2::Span::call_site()))
}
