//! Relations a model reads and the columns it uses outside its select list.

use sqlbabel_semantics::dialects::types::DialectProfile;
use sqlbabel_syntax::Expression;
use sqlbabel_syntax::expressions::queries::models::Join;

/// One relation a model may read, with the columns SQLBuild knows it has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsageTable {
    pub name: String,
    pub columns: Vec<String>,
}

/// One column of a physical relation a clause reads, at its position in the analysed SQL.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UsageFact {
    /// The clause, such as `where` or `join_on`.
    pub context: &'static str,
    /// The column as written, with its qualifier.
    pub expression: String,
    pub source_name: String,
    pub column: String,
    pub start: Option<usize>,
    pub line: Option<usize>,
    pub column_offset: Option<usize>,
}

/// A relation one query level reads: its name in scope, its physical name, and its known columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct QuerySource {
    /// Its name in scope, resolved as written.
    pub(crate) alias: String,
    /// `None` for a CTE, a derived table or a table function.
    pub(crate) physical: Option<String>,
    /// `None` when its columns are unknown, so it never claims an unqualified name.
    pub(crate) columns: Option<Vec<String>>,
}

/// A CTE a query level can read, and its output columns when known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VisibleCte {
    /// Its name, resolved as written.
    pub(crate) name: String,
    pub(crate) columns: Option<Vec<String>>,
}

/// What every query level of one model is analysed against.
#[derive(Clone, Copy, Debug)]
pub(crate) struct UsageInput<'a> {
    pub(crate) tables: &'a [UsageTable],
    /// How the model's dialect resolves and compares names.
    pub(crate) profile: &'static dyn DialectProfile,
}

/// The relations one query level reads and the joins between them, join groups opened up.
#[derive(Debug)]
pub(crate) struct LevelRelations<'a> {
    pub(crate) relations: Vec<&'a Expression>,
    pub(crate) joins: Vec<&'a Join>,
}

/// One known column of a relation at a query level, under its resolved name.
#[derive(Debug)]
pub(crate) struct LevelColumn<'a> {
    /// The relation's position among the level's sources.
    pub(crate) source: usize,
    /// The column as SQLBuild lists it.
    pub(crate) listed: &'a str,
    pub(crate) resolved: String,
}
