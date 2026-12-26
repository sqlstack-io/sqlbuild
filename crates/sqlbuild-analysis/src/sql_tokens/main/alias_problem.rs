//! Why a model's `alias` cannot name its table in the project's dialect, if it cannot.

use sqlbabel_syntax::tokens::errors::Error as TokenError;
use sqlbabel_syntax::tokens::models::{Token, TokenType};

use crate::analysis_route::constants::{BIGQUERY_DIALECT, DATABRICKS_DIALECT};
use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::AnalysisRoute;
use crate::sql_tokens::constants::{UNITY_CATALOG_REFUSED_CHARACTERS, UNITY_CATALOG_RULE};
use crate::sql_tokens::main::quoted_alias::quoted_alias;
use sqlbuild_model_config::model_validation::models::AliasProblem;

/// What is wrong with `alias` as a table name in `dialect_name`, read with SQLBabel's rules for it.
#[must_use]
pub fn alias_problem(dialect_name: Option<&str>, alias: &str) -> Option<AliasProblem> {
    let engine: &str = match dialect_name? {
        BIGQUERY_DIALECT => "BigQuery",
        DATABRICKS_DIALECT => "Databricks",
        _ => return None,
    };
    let AnalysisRoute::Native(native) = analysis_route(dialect_name) else {
        return None;
    };
    let tokens: Vec<Token> = match native.tokens(alias) {
        Ok(tokens) => tokens,
        Err(TokenError::Tokenize { .. }) => Vec::new(),
        Err(error) => {
            return Some(AliasProblem {
                message: format!("alias {alias} could not be read as {engine} SQL: {error}"),
                help: format!(
                    "write the name bare, or in backticks, the way {engine} quotes names"
                ),
            });
        }
    };
    let name: String = match tokens.as_slice() {
        [token] if token.token_type == TokenType::String && alias.starts_with('"') => {
            return Some(double_quoted(dialect_name, engine, alias, &token.text));
        }
        [token] if token.token_type == TokenType::QuotedIdentifier => token.text.clone(),
        _ => alias.to_owned(),
    };
    let refused = |character: char| {
        character.is_control() || UNITY_CATALOG_REFUSED_CHARACTERS.contains(character)
    };
    (dialect_name == Some(DATABRICKS_DIALECT) && name.chars().any(refused)).then(|| AliasProblem {
        message: format!(
            "alias {} names a table Unity Catalog cannot hold: {UNITY_CATALOG_RULE}",
            quoted_alias(dialect_name, alias).unwrap_or_else(|| alias.to_owned())
        ),
        help: format!(
            "choose a name without them, such as {}",
            name.chars()
                .map(|character| if refused(character) { '_' } else { character })
                .collect::<String>()
        ),
    })
}

/// The refusal of a double-quoted `alias` that `engine` reads as a string, naming any table earlier builds made of it.
fn double_quoted(
    dialect_name: Option<&str>,
    engine: &str,
    alias: &str,
    inner: &str,
) -> AliasProblem {
    let mut help: String = format!(
        "write the name bare, {inner}, or in backticks, `{inner}`, the way {engine} quotes names"
    );
    let held = |character: char| {
        character != '`'
            && !character.is_control()
            && !UNITY_CATALOG_REFUSED_CHARACTERS.contains(character)
    };
    if dialect_name == Some(DATABRICKS_DIALECT) && alias.chars().all(held) {
        help.push_str(&format!(
            "; a build with this alias created a table named {}, quote characters included, \
             which SQLBuild no longer manages: rename or drop it yourself",
            alias.to_lowercase()
        ));
    }
    AliasProblem {
        message: format!("alias {alias} is a string in {engine} SQL, not a quoted name"),
        help,
    }
}
