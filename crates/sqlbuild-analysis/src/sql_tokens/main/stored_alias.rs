//! The name a model's `alias` written in its dialect's own quotes stores as.

use sqlbabel_syntax::tokens::errors::Error as TokenError;
use sqlbabel_syntax::tokens::models::{Token, TokenType};

use crate::analysis_route::constants::{BIGQUERY_DIALECT, DATABRICKS_DIALECT};
use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::AnalysisRoute;

/// The name inside `alias` when it is one name in `dialect_name`'s backticks; `None` otherwise, as written.
#[must_use]
pub fn stored_alias(dialect_name: Option<&str>, alias: &str) -> Option<String> {
    if !matches!(dialect_name, Some(BIGQUERY_DIALECT | DATABRICKS_DIALECT)) {
        return None;
    }
    let AnalysisRoute::Native(native) = analysis_route(dialect_name) else {
        return None;
    };
    let tokens: Vec<Token> = match native.tokens(alias) {
        Ok(tokens) => tokens,
        Err(TokenError::Tokenize { .. }) => return None,
        Err(_) => return None,
    };
    match tokens.as_slice() {
        [token] if token.token_type == TokenType::QuotedIdentifier => Some(token.text.clone()),
        _ => None,
    }
}
