//! The `#[pyfunction]` a keyword or signature entry adds in front of the binding function.

use proc_macro2::{Ident, Span, TokenStream};
use quote::quote;
use syn::spanned::Spanned;
use syn::{
    Attribute, FnArg, GenericArgument, GenericParam, ItemFn, Lifetime, Pat, PathArguments, Type,
};

use crate::entry::models::EntryKind;

/// How an entry reads its keywords.
#[derive(Clone, Copy)]
enum Reader {
    /// `KeywordArguments::read`: names outside the spec are refused; a missing optional is `None`.
    Keywords,
    /// `Request::new`: every name read is required.
    Request,
}

impl Reader {
    fn type_name(self) -> &'static str {
        match self {
            Self::Keywords => "KeywordArguments",
            Self::Request => "Request",
        }
    }
}

/// The `#[pyfunction]` named `entry_name` that `kind` asks for in front of `function`.
pub(crate) fn entry_function(
    function: &ItemFn,
    kind: &EntryKind,
    entry_name: &Ident,
) -> syn::Result<TokenStream> {
    let target: &Ident = &function.sig.ident;
    let generics: &syn::Generics = &function.sig.generics;
    let output: &syn::ReturnType = &function.sig.output;
    let lifetime: Lifetime = entry_lifetime(generics);
    let docs: Vec<&Attribute> = function
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("doc"))
        .collect();
    let header: TokenStream = quote! {
        #(#docs)*
        #[::pyo3::pyfunction]
    };
    let (name, reader, read) = match kind {
        EntryKind::Register => return Ok(TokenStream::new()),
        EntryKind::Signature { name, signature } => {
            let inputs = &function.sig.inputs;
            let names: Vec<Ident> = inputs
                .iter()
                .map(parameter_name)
                .collect::<syn::Result<_>>()?;
            return Ok(quote! {
                #header
                #[pyo3(name = #name, signature = (#signature))]
                fn #entry_name #generics (#inputs) #output {
                    #target(#(#names),*)
                }
            });
        }
        EntryKind::Keywords { name, spec } => (
            name,
            Reader::Keywords,
            quote!(::sqlbuild_python_base::boundary::models::KeywordArguments::read(py, #name, options, #spec)?),
        ),
        EntryKind::Request { name } => (
            name,
            Reader::Request,
            quote!(::sqlbuild_python_base::boundary::models::Request::new(#name, options.as_ref())?),
        ),
    };
    let keywords: Ident = Ident::new("options", Span::call_site());
    let arguments: Vec<TokenStream> = function
        .sig
        .inputs
        .iter()
        .map(|input| match input {
            FnArg::Typed(typed) => argument(&typed.pat, &typed.ty, &keywords, reader),
            FnArg::Receiver(receiver) => Err(syn::Error::new(
                receiver.span(),
                "a Python entry takes plain named parameters",
            )),
        })
        .collect::<syn::Result<_>>()?;
    Ok(quote! {
        #header
        #[pyo3(name = #name, signature = (**options))]
        #[allow(unused_variables)]
        fn #entry_name #generics (
            py: ::pyo3::Python<#lifetime>,
            options: ::core::option::Option<::pyo3::Bound<#lifetime, ::pyo3::types::PyDict>>,
        ) #output {
            let #keywords = #read;
            #target(#(#arguments),*)
        }
    })
}

/// The argument for the parameter `pattern: ty`. The reader itself and `Python` pass through;
/// `Bound` and `bool` parameters read the keyword of their name (a leading `_` dropped), casting a
/// `Bound` of another type than `PyAny`; tuples read each of their names; any other type `T` reads
/// itself with `T::read(&keywords)`.
fn argument(
    pattern: &Pat,
    ty: &Type,
    keywords: &Ident,
    reader: Reader,
) -> syn::Result<TokenStream> {
    if let (Pat::Tuple(patterns), Type::Tuple(types)) = (pattern, ty)
        && patterns.elems.len() == types.elems.len()
    {
        let values: Vec<TokenStream> = patterns
            .elems
            .iter()
            .zip(&types.elems)
            .map(|(pattern, ty)| argument(pattern, ty, keywords, reader))
            .collect::<syn::Result<_>>()?;
        return Ok(quote!((#(#values,)*)));
    }
    let Pat::Ident(name) = pattern else {
        return Err(syn::Error::new(
            pattern.span(),
            "a keyword entry reads named parameters and tuples of them",
        ));
    };
    let key: String = name.ident.to_string().trim_start_matches('_').to_owned();
    let (reference, inner): (TokenStream, &Type) = match ty {
        Type::Reference(reference) => (quote!(&), reference.elem.as_ref()),
        _ => (TokenStream::new(), ty),
    };
    let read: &str = match reader {
        Reader::Keywords => "value",
        Reader::Request => "get",
    };
    let read: Ident = Ident::new(read, Span::call_site());
    match (type_name(inner).as_deref(), reader) {
        (Some(found), _) if found == reader.type_name() => Ok(quote!(#reference #keywords)),
        (Some("Python"), _) => Ok(quote!(py)),
        (Some("Bound"), _) if bound_of_any(inner) => Ok(quote!(#reference #keywords.#read(#key)?)),
        (Some("Bound"), _) => Ok(quote!(#reference #keywords.#read(#key)?.cast_into()?)),
        (Some("bool"), Reader::Keywords) => Ok(quote!(#keywords.flag(#key)?)),
        (Some(_), Reader::Keywords) => Ok(quote!(#reference <#inner>::read(&#keywords)?)),
        _ => Err(syn::Error::new(
            ty.span(),
            "a request entry reads only `Bound` and `&Bound` parameters by name",
        )),
    }
}

/// Whether `ty` is `Bound<'_, PyAny>`.
fn bound_of_any(ty: &Type) -> bool {
    let Type::Path(path) = ty else { return false };
    let Some(segment) = path.path.segments.last() else {
        return false;
    };
    let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return false;
    };
    arguments.args.iter().any(|argument| {
        matches!(argument, GenericArgument::Type(Type::Path(inner))
            if inner.path.segments.last().is_some_and(|segment| segment.ident == "PyAny"))
    })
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
        Type::Path(path) => path
            .path
            .segments
            .last()
            .map(|segment| segment.ident.to_string()),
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
        .unwrap_or_else(|| Lifetime::new("'_", Span::call_site()))
}
