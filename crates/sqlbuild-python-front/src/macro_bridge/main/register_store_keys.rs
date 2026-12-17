//! Register the store keys functions and classes.

use crate::macro_bridge::main::context_store_token::context_store_token;
use crate::macro_bridge::main::macro_store_token::macro_store_token;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;

/// Digest the whole context a macro may read, or None when a value has no stable text.
#[python_entry("context_store_token", keywords = (&["macro_context", "declarations"], &[]))]
fn context_store_token_keywords<'py>(
    arguments: KeywordArguments<'py>,
) -> pyo3::PyResult<Option<String>> {
    context_store_token(
        &arguments.value("macro_context")?,
        &arguments.value("declarations")?,
    )
}

/// Name a macro by its name, file, identity and exact source, or None when it has no key.
#[python_entry("macro_store_token", keywords = (&["loaded", "identity"], &[]))]
fn macro_store_token_keywords<'py>(
    arguments: KeywordArguments<'py>,
) -> pyo3::PyResult<Option<String>> {
    macro_store_token(&arguments.value("loaded")?, &arguments.value("identity")?)
}
