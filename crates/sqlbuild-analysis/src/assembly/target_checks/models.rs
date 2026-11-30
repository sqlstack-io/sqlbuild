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

/// Two resources that write one relation on a target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateRelation {
    /// The target, or `None` for a project without named targets.
    pub target: Option<String>,
    pub relation: String,
    pub first: String,
    pub second: String,
}
