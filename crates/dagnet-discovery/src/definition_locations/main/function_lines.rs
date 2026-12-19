//! The lines a module's top-level function is written on, from its first decorator.

use ruff_python_ast::Stmt;
use ruff_text_size::Ranged;

use crate::cpython_tree::main::parse_cpython_module::parse_cpython_module;
use crate::cpython_tree::main::source_position::source_position;
use crate::cpython_tree::models::ParsedSource;

/// The 1-based first and last lines of top-level function `name` with its decorators; `None` when it isn't there or the module does not parse.
#[must_use]
pub fn function_lines(
    contents: &str,
    name: &str,
    python_version: (u8, u8),
) -> Option<(usize, usize)> {
    let parsed: ParsedSource = parse_cpython_module(contents, python_version)?;
    let function = parsed
        .module
        .body
        .iter()
        .find_map(|statement| match statement {
            Stmt::FunctionDef(function) if function.name.id.as_str() == name => Some(function),
            _ => None,
        })?;
    let start = function
        .decorator_list
        .iter()
        .map(Ranged::start)
        .chain([function.start()])
        .min()?;
    let end = function.end().checked_sub(1.into())?.max(start);
    Some((
        source_position(&parsed.lines, start).0,
        source_position(&parsed.lines, end).0,
    ))
}
