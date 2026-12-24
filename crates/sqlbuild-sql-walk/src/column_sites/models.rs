//! The column a rename targets and the sites that use it.

use std::collections::HashSet;

use serde::Serialize;
use sqlbabel_syntax::expressions::queries::models::Cte;

use crate::direct_uses::models::UsageTable;

/// The column to find, lowercased, and the relations whose column it is.
#[derive(Debug)]
pub struct ColumnTarget<'a> {
    pub column: String,
    /// The relations SQLBuild knows, with their columns.
    pub tables: &'a [UsageTable],
    pub target_tables: HashSet<String>,
    pub target_ctes: HashSet<String>,
    /// The scopes whose output names a rename of the column also renames.
    pub output_ctes: HashSet<String>,
}

/// Every site that uses the target column, by kind.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnSites {
    pub references: Vec<ReferenceSite>,
    pub stars: Vec<ScopedSpan>,
    pub joins: Vec<ScopedSpan>,
    pub unresolved: Vec<ScopedSpan>,
    pub outputs: Vec<OutputSite>,
    pub star_outputs: Vec<String>,
}

/// One column reference that reads the target, with its name's span.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceSite {
    pub start: usize,
    pub end: usize,
    pub name_start: usize,
    pub name_end: usize,
    pub scope: String,
    pub projection: Option<ProjectionSite>,
}

/// The select item a reference is, and its alias when it has one.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectionSite {
    pub alias: Option<String>,
    pub alias_start: Option<usize>,
    pub alias_end: Option<usize>,
}

/// A star, join or unresolved reference in one scope.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopedSpan {
    pub start: Option<usize>,
    pub end: Option<usize>,
    pub scope: String,
}

/// A select item of an output scope that names the column.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputSite {
    pub scope: String,
    pub start: Option<usize>,
    pub end: Option<usize>,
    pub alias_start: Option<usize>,
    pub alias_end: Option<usize>,
}

/// What a relation a query level reads is.
#[derive(Debug)]
pub(crate) enum SourceKind {
    Table {
        name: String,
        qualified: bool,
    },
    Cte(String),
    /// An aliased join group, read by its members.
    Group(Vec<Source>),
    Other,
}

/// A relation one query level reads, by the name it is read by, and the columns it claims.
#[derive(Debug)]
pub(crate) struct Source {
    pub(crate) alias: String,
    pub(crate) kind: SourceKind,
    pub(crate) columns: Vec<String>,
}

/// The CTEs a query level can read, in definition order.
#[derive(Clone, Debug, Default)]
pub(crate) struct Visible<'a> {
    pub(crate) ctes: Vec<&'a Cte>,
}

/// Where one query is walked: its scope role, the CTEs it reads, the scopes correlated names resolve in, and whether it names no outputs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct QueryScope<'s, 'a> {
    pub(crate) role: &'s str,
    pub(crate) visible: &'s Visible<'a>,
    pub(crate) outer: &'s [&'s [Source]],
    pub(crate) later: bool,
}

/// How a column reference resolves.
#[derive(Debug)]
pub(crate) enum Resolution {
    Target,
    Other,
    Unknown,
}
