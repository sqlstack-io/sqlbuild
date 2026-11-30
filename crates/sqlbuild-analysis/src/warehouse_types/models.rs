//! The SQLBabel parsers that read warehouse type names.

use sqlbabel_syntax::tokens::models::Dialect;

/// Which SQLBabel parser reads a type name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeParser {
    /// `sqlbabel-syntax-postgres`'s type grammar.
    Postgres,
    /// A cast target read by `sqlbabel-syntax-bigquery`.
    BigQuery,
    /// A cast target read by SQLBabel's core parser for the dialect.
    Core(Dialect),
}
