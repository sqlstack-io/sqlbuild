//! `invalid_toml_text`: how a configuration file's TOML error reads, with its line and column.

use dagnet_discovery::errors::ConfigError;

/// `contains invalid TOML: <message>`, followed by the line and column when the parser gives them.
#[must_use]
pub fn invalid_toml_text(error: &ConfigError) -> String {
    let position = match (error.line, error.column) {
        (Some(line), Some(column)) => format!(" (at line {line}, column {column})"),
        (Some(line), None) => format!(" (at line {line})"),
        _ => String::new(),
    };
    format!("contains invalid TOML: {}{position}", error.message)
}
