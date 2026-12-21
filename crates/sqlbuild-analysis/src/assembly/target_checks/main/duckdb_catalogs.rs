//! The databases a DuckDB or MotherDuck connection can see, by the names DuckDB gives them.

use std::path::Path;

use crate::assembly::target_checks::constants::{
    DUCKDB_BUILTIN_CATALOGS, DUCKDB_FILE_ATTACH_TYPES, DUCKDB_MEMORY_CATALOG,
    DUCKDB_MEMORY_DATABASE, MOTHERDUCK_DATABASE_PREFIX,
};
use crate::assembly::target_checks::models::{AttachedDatabase, Catalog, CatalogOrigin};

/// The connection's own database first, then each attached database and the built-in databases.
#[must_use]
pub fn duckdb_catalogs(
    motherduck: bool,
    database: Option<&str>,
    attached: &[AttachedDatabase],
) -> Vec<Catalog> {
    let mut catalogs: Vec<Catalog> = Vec::new();
    let connection: Option<Catalog> = database.and_then(|database| {
        if motherduck {
            let name: &str = database
                .strip_prefix(MOTHERDUCK_DATABASE_PREFIX)
                .unwrap_or(database);
            return named(
                name.split('?').next().unwrap_or_default(),
                CatalogOrigin::MotherDuck,
            );
        }
        if database.starts_with(DUCKDB_MEMORY_DATABASE) {
            return named(DUCKDB_MEMORY_CATALOG, CatalogOrigin::Memory);
        }
        named(file_stem(database), CatalogOrigin::File)
    });
    catalogs.extend(connection);
    for entry in attached {
        let name: Option<&str> = entry
            .alias
            .as_deref()
            .filter(|alias| !alias.is_empty())
            .or_else(|| {
                entry
                    .kind
                    .as_deref()
                    .is_none_or(|kind| {
                        DUCKDB_FILE_ATTACH_TYPES
                            .iter()
                            .any(|file_kind| kind.eq_ignore_ascii_case(file_kind))
                    })
                    .then(|| file_stem(&entry.path))
            });
        catalogs.extend(name.and_then(|name| named(name, CatalogOrigin::Attached)));
    }
    catalogs.extend(
        DUCKDB_BUILTIN_CATALOGS
            .iter()
            .filter_map(|name| named(name, CatalogOrigin::Builtin)),
    );
    catalogs
}

/// The file name of `path` up to its first dot after any leading dots, as DuckDB names it.
fn file_stem(path: &str) -> &str {
    let name: &str = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path);
    name.split('.')
        .find(|part| !part.is_empty())
        .unwrap_or_default()
}

/// A catalog called `name`, unless `name` is empty.
fn named(name: &str, origin: CatalogOrigin) -> Option<Catalog> {
    (!name.is_empty()).then(|| Catalog {
        name: name.to_owned(),
        origin,
    })
}
