//! The target namespace check failures.

use crate::assembly::target_checks::models::{
    CaseCollision, CatalogSchemaClash, DuplicateRelation, LoaderCollision, MissingParts,
};

/// One target namespace check failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetError {
    /// A resource of an adapter that needs both parts resolved without some of them.
    MissingParts(MissingParts),
    /// Two targets on one connection write managed loader data to one namespace.
    LoaderCollision(LoaderCollision),
    /// A managed write, named by its label, without an explicit physical schema.
    ManagedWriteSchema(String),
    /// A named target without an explicit schema.
    NamedTargetSchema(String),
    /// An intermediate loader, by name, whose schema resolves to the target's `preserve`.
    PreservedLoaderSchema(String),
    /// A target, by name, whose schema is `preserve`, with assets or checks and no default schema.
    PreservedNodeResults(String),
    /// A target, by name, whose schema is `preserve`, with loaders and no loader schema.
    PreservedLoaderResults(String),
    /// A target whose `schema` names no single schema, with no loader or adapter default schema for the named tables.
    UnplacedOwnTables {
        target: Option<String>,
        adapter: String,
        tables: &'static str,
        schema: Option<String>,
    },
    /// Two resources that write one relation on a target.
    DuplicateRelation(DuplicateRelation),
    /// Two resources whose relations differ only in case or quotes, which SQLBuild matches as one.
    CaseCollision(CaseCollision),
    /// A DuckDB resource whose schema has the name of a database the connection can see.
    CatalogSchemaClash(CatalogSchemaClash),
}
