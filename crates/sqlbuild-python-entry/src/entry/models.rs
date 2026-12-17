//! What a `#[python_entry]` attribute asks for.

use proc_macro2::TokenStream;
use syn::parse::{Parse, ParseStream};
use syn::{Expr, Ident, LitStr, Token, parenthesized};

/// The Python entry point the attribute adds, if any.
pub(crate) enum EntryKind {
    /// Register the `#[pyfunction]` as it is.
    Register,
    /// `name(**options)`, read through `KeywordArguments::read` with the names `spec` lists.
    Keywords { name: LitStr, spec: Box<Expr> },
    /// `name(**options)`, read through `Request::new`.
    Request { name: LitStr },
    /// `name` with the PyO3 `signature`, passing its parameters on.
    Signature {
        name: LitStr,
        signature: TokenStream,
    },
}

impl Parse for EntryKind {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        if input.is_empty() {
            return Ok(Self::Register);
        }
        let name: LitStr = input.parse()?;
        input.parse::<Token![,]>()?;
        let kind: Ident = input.parse()?;
        let entry: Self = match kind.to_string().as_str() {
            "keywords" => {
                input.parse::<Token![=]>()?;
                Self::Keywords {
                    name,
                    spec: Box::new(input.parse()?),
                }
            }
            "request" => Self::Request { name },
            "signature" => {
                input.parse::<Token![=]>()?;
                let content;
                parenthesized!(content in input);
                Self::Signature {
                    name,
                    signature: content.parse()?,
                }
            }
            _ => {
                return Err(syn::Error::new(
                    kind.span(),
                    "expected `keywords = SPEC`, `request` or `signature = (...)`",
                ));
            }
        };
        input.parse::<Option<Token![,]>>()?;
        if !input.is_empty() {
            return Err(input.error("unexpected tokens after the entry kind"));
        }
        Ok(entry)
    }
}
