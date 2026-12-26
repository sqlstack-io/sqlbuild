//! The target namespace check failures, with the values their messages name.

/// A resource whose relation location misses a database or schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingParts {
    pub adapter_name: String,
    pub resource_kind: String,
    pub resource_name: String,
    pub database: Option<String>,
    pub schema: Option<String>,
}

/// Two targets and the first namespace they share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoaderCollision {
    pub left_target: String,
    pub right_target: String,
    pub database: Option<String>,
    pub schema: Option<String>,
}

/// One relation a build writes, with the resource that writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenRelation {
    /// The resource as a message names it, such as `model 'orders'`.
    pub resource: String,
    /// The relation's qualified name as the adapter renders it.
    pub relation: String,
}

/// Two written relations whose names match ignoring case and quotes, and whether only that matching joins them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelationClash<'a> {
    pub first: &'a WrittenRelation,
    pub second: &'a WrittenRelation,
    /// The dialect's name comparison does not join the names; SQLBuild's case- and quote-free matching does.
    pub case_only: bool,
}

/// Two resources whose relations differ only in case or quotes on a target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseCollision {
    /// The target, or `None` for a project without named targets.
    pub target: Option<String>,
    pub first: WrittenRelation,
    pub second: WrittenRelation,
}

/// Two resources that write one relation on a target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateRelation {
    /// The target, or `None` for a project without named targets.
    pub target: Option<String>,
    pub relation: String,
    pub first: String,
    pub second: String,
}

/// Where a DuckDB connection's database gets its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogOrigin {
    /// The connection's database file, named up to the first dot.
    File,
    /// The connection's MotherDuck database.
    MotherDuck,
    /// The connection's in-memory database.
    Memory,
    /// A database the connection attaches.
    Attached,
    /// A database every DuckDB connection has.
    Builtin,
}

/// A database a DuckDB connection can see, by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    pub name: String,
    pub origin: CatalogOrigin,
}

/// A resource whose schema has the name of a database, so two-part names are ambiguous.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogSchemaClash {
    /// The resource as a message names it, such as `model 'orders'`.
    pub resource: String,
    pub schema: String,
    pub catalog: Catalog,
    /// For a source, the model or seed that writes its schema into the connection's database.
    pub writer: Option<String>,
}

/// One `attach` entry of a DuckDB connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachedDatabase {
    pub alias: Option<String>,
    pub path: String,
    /// The entry's `type`, or `None` for a DuckDB file.
    pub kind: Option<String>,
}
