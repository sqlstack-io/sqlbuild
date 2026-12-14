//! Resolve one import statement to the module and package files it runs.

use std::path::{Path, PathBuf};

use ruff_python_ast::StmtImportFrom;

use crate::module_imports::constants::{INIT_FILE_NAME, STAR_IMPORT_NAME};

/// The parts of a dotted module name.
pub(crate) fn dotted(name: &str) -> Vec<String> {
    name.split('.').map(str::to_owned).collect()
}

/// The `__init__.py` of each package enclosing `path`, innermost first.
pub(crate) fn enclosing_inits(path: &Path) -> Vec<PathBuf> {
    let mut inits: Vec<PathBuf> = Vec::new();
    for parent in path.ancestors().skip(1) {
        let init: PathBuf = parent.join(INIT_FILE_NAME);
        if !init.is_file() {
            break;
        }
        if init != path {
            inits.push(init);
        }
    }
    inits
}

/// The files `from … import …` runs: the module, then each imported name that is a submodule.
pub(crate) fn from_import_files(
    import: &StmtImportFrom,
    path: &Path,
    search_roots: &[PathBuf],
) -> Vec<PathBuf> {
    let module: Vec<String> = import
        .module
        .as_ref()
        .map_or_else(Vec::new, |name| dotted(name.as_str()));
    let mut targets: Vec<Vec<String>> = vec![module.clone()];
    for alias in &import.names {
        if alias.name.as_str() != STAR_IMPORT_NAME {
            let mut parts: Vec<String> = module.clone();
            parts.push(alias.name.as_str().to_owned());
            targets.push(parts);
        }
    }
    if import.level == 0 {
        return targets
            .iter()
            .flat_map(|parts| absolute_files(parts, search_roots))
            .collect();
    }
    let mut base: PathBuf = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    for _ in 1..import.level {
        base = base
            .parent()
            .map_or_else(|| base.clone(), Path::to_path_buf);
    }
    targets
        .iter()
        .flat_map(|parts| prefix_files(&base, parts))
        .collect()
}

/// The files importing `parts` runs, from the first root with its package, else its folder.
pub(crate) fn absolute_files(parts: &[String], search_roots: &[PathBuf]) -> Vec<PathBuf> {
    let Some(first) = parts.first() else {
        return Vec::new();
    };
    let root: Option<&PathBuf> = search_roots
        .iter()
        .find(|root| module_file(root, &parts[..1]).is_some())
        .or_else(|| search_roots.iter().find(|root| root.join(first).is_dir()));
    root.map_or_else(Vec::new, |root| prefix_files(root, parts))
}

/// Each of `base/parts[..1]`, `base/parts[..2]`, … that is a module or package initializer.
fn prefix_files(base: &Path, parts: &[String]) -> Vec<PathBuf> {
    (1..=parts.len())
        .filter_map(|end| module_file(base, &parts[..end]))
        .collect()
}

/// The package initializer or module file `parts` names under `base`.
fn module_file(base: &Path, parts: &[String]) -> Option<PathBuf> {
    let candidate: PathBuf = parts
        .iter()
        .fold(base.to_path_buf(), |path, part| path.join(part));
    let package: PathBuf = candidate.join(INIT_FILE_NAME);
    if package.is_file() {
        return Some(package);
    }
    let name: &String = parts.last()?;
    let module: PathBuf = candidate.with_file_name(format!("{name}.py"));
    module.is_file().then_some(module)
}
