//! What the parse asks of the interpreter it runs for.

use crate::argv::models::{Namespace, TypeFailure, Value};

/// The interpreter-owned pieces of a parse: converters, `repr` and version.
pub trait ArgvHost {
    fn usage_exit(&self, _command: &str) -> i64 {
        2
    }
    /// Apply the `type=` converter named `converter` to `text`.
    fn convert(&mut self, converter: &str, text: &str) -> Result<Value, TypeFailure>;
    /// Python's `repr` of a command-line string.
    fn repr(&self, text: &str) -> String;
    /// The installed version `--version` prints.
    fn program_version(&mut self) -> String;
}

/// A parsed namespace and the strings no action consumed.
pub type KnownArgs = (Namespace, Vec<String>);
