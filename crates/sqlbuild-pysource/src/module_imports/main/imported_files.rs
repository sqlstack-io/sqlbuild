//! `imported_files`: the files one Python module's imports and package initializers run.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use ruff_python_ast::Stmt;

use crate::cpython_tree::main::parse_cpython_module::parse_cpython_module;
use crate::cpython_tree::main::walk_breadth_first::walk_breadth_first;
use crate::cpython_tree::models::{CpythonNode, ParsedSource};
use crate::module_imports::_helpers::module_files::{
    absolute_files, dotted, enclosing_inits, from_import_files,
};

/// The package initializers enclosing `path`, then the files its imports run, resolved from
/// `search_roots` as the import system would; in first-seen order without repeats. Source that
/// does not parse contributes only the initializers.
pub fn imported_files(
    path: &Path,
    source: &str,
    search_roots: &[PathBuf],
    python_version: (u8, u8),
) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = enclosing_inits(path);
    let parsed: Option<ParsedSource> = parse_cpython_module(source, python_version);
    if let Some(parsed) = &parsed {
        let roots: Vec<CpythonNode<'_>> =
            parsed.module.body.iter().map(CpythonNode::Stmt).collect();
        for node in walk_breadth_first(roots) {
            match node {
                CpythonNode::Stmt(Stmt::Import(import)) => {
                    for alias in &import.names {
                        files.extend(absolute_files(&dotted(alias.name.as_str()), search_roots));
                    }
                }
                CpythonNode::Stmt(Stmt::ImportFrom(import)) => {
                    files.extend(from_import_files(import, path, search_roots));
                }
                _ => {}
            }
        }
    }
    let mut seen: HashSet<PathBuf> = HashSet::new();
    files.retain(|file| seen.insert(file.clone()));
    files
}
