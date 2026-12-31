//! A file path a DuckDB statement names.

/// A place in SQL where DuckDB reads or writes a file, by the character range of what is written there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilePathSite {
    /// A single-quoted relative path, quotes included, and its value.
    Relative {
        start: usize,
        end: usize,
        value: String,
    },
    /// A path written as something other than a string literal, such as an expression, so the root can't be written in front of it.
    Unspliceable { start: usize, end: usize },
}
