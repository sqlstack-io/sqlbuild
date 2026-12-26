//! A stored model alias written back as SQL in its dialect's own quotes.

use sqlbabel_syntax::tokens::errors::Error as TokenError;
use sqlbabel_syntax::tokens::models::{Token, TokenType};

use crate::analysis_route::constants::{BIGQUERY_DIALECT, DATABRICKS_DIALECT};
use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::AnalysisRoute;
use crate::sql_tokens::main::reserves_relation_name::reserves_relation_name;

/// `name` in `dialect_name`'s backticks when SQL can't read it bare; `None` when it can, or is quoted.
#[must_use]
pub fn quoted_alias(dialect_name: Option<&str>, name: &str) -> Option<String> {
    let escaped: String = match dialect_name? {
        BIGQUERY_DIALECT => name
            .replace('\\', "\\\\")
            .replace('`', "\\`")
            .replace('\n', "\\n")
            .replace('\r', "\\r"),
        DATABRICKS_DIALECT => name.replace('`', "``"),
        _ => return None,
    };
    let AnalysisRoute::Native(native) = analysis_route(dialect_name) else {
        return None;
    };
    let tokens: Vec<Token> = match native.tokens(name) {
        Ok(tokens) => tokens,
        Err(TokenError::Tokenize { .. }) => Vec::new(),
        Err(_) => Vec::new(),
    };
    let readable: bool = match tokens.as_slice() {
        [token] if token.token_type == TokenType::QuotedIdentifier => true,
        [token] if matches!(token.token_type, TokenType::Identifier | TokenType::Var) => {
            token.text == name && !reserves_relation_name(dialect_name?, name)
        }
        _ => false,
    };
    (!readable).then(|| format!("`{escaped}`"))
}
