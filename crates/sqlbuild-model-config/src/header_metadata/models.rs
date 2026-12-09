//! Parsed MODEL header metadata whose leaves are the caller's own authored values.

use crate::errors::ConfigError;

/// One audit instance; every field holds the authored value Python would store.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedAudit<N> {
    pub definition_name: N,
    pub arguments: Vec<(N, N)>,
    pub name: Option<N>,
    pub description: Option<N>,
    /// The authored severity text, which names one of the audit severities.
    pub severity: Option<N>,
    pub run_scope: Option<N>,
    /// The authored boolean, or `None` for Python's default of `False`.
    pub always_run: Option<N>,
    pub thresholds: Option<ParsedThresholds>,
    pub minimum_samples: Option<N>,
    pub evidence_limit: Option<N>,
    /// The authored mapping of JSON values, reported with results and never evaluated.
    pub meta: Option<N>,
}

/// One measurement threshold bound with its limits as Python floats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ThresholdBound {
    Below(f64),
    Above(f64),
    /// The lower and upper limits.
    Outside(f64, f64),
}

/// One limit passed to a measurement threshold bound, as Python sees its type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ThresholdInput {
    Absent,
    Boolean,
    Number(f64),
}

/// An audit's warn and error thresholds; at least one is set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParsedThresholds {
    pub warn: Option<ThresholdBound>,
    pub error: Option<ThresholdBound>,
}

/// Where one columns mapping is read and which column shapes it accepts.
#[derive(Clone, Copy, Debug)]
pub struct ColumnRequest<'a> {
    pub path: &'a str,
    /// The label messages name, such as `model` or `schema 'orders'`.
    pub label: &'a str,
    pub require_columns: bool,
    /// The MODEL header's own columns, the only ones that may set `migrate_from`, `key` and `references`.
    pub model_header: bool,
}

/// One MODEL column.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedColumn<N> {
    pub name: N,
    pub column_type: Option<N>,
    pub nullable: Option<N>,
    pub description: Option<N>,
    pub audits: Vec<ParsedAudit<N>>,
    pub migrate_from: Option<N>,
    /// Whether the column is the table's single-column primary key (`key primary`).
    pub primary_key: bool,
    /// The single-column foreign key `references (to ..., field ...)` declares.
    pub references: Option<ParsedReference<N>>,
}

/// A foreign key's target call, such as `__ref("customers")`, and the target column.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedReference<N> {
    pub to: N,
    pub field: N,
}

/// One foreign key: its columns, the target call they reference, and the target's columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForeignKey {
    pub columns: Vec<String>,
    pub to: String,
    pub fields: Vec<String>,
}

/// A table's declared primary key columns, in key order, and its foreign keys.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeclaredKeys {
    pub primary: Vec<String>,
    pub foreign: Vec<ForeignKey>,
}

/// The authored-node values the generated key audits are built from, owned by the caller.
#[derive(Clone, Debug)]
pub struct KeyVocabulary<N> {
    pub not_null: N,
    pub unique: N,
    pub relationships: N,
    pub unique_combination: N,
    pub relationships_combination: N,
    pub to: N,
    pub field: N,
    pub columns: N,
    pub fields: N,
    pub error: N,
    pub not_nullable: N,
}

impl<N> KeyVocabulary<N> {
    /// The same vocabulary borrowed, for headers parsed as references to their nodes.
    #[must_use]
    pub const fn borrowed(&self) -> KeyVocabulary<&N> {
        KeyVocabulary {
            not_null: &self.not_null,
            unique: &self.unique,
            relationships: &self.relationships,
            unique_combination: &self.unique_combination,
            relationships_combination: &self.relationships_combination,
            to: &self.to,
            field: &self.field,
            columns: &self.columns,
            fields: &self.fields,
            error: &self.error,
            not_nullable: &self.not_nullable,
        }
    }
}

/// The MODEL header's columns and model-level audits, each parsed or stopped on its own.
#[derive(Clone, Debug, PartialEq)]
pub struct HeaderMetadata<N> {
    pub columns: Result<Vec<ParsedColumn<N>>, ConfigError>,
    pub audits: Result<Vec<ParsedAudit<N>>, ConfigError>,
}

/// One `dynamic_columns` family; `aggregate` is upper-cased as Python stores it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DynamicFamily {
    pub name: String,
    pub pivot_column: String,
    pub value_column: String,
    pub aggregate: String,
    pub data_type: String,
    pub name_pattern: Option<String>,
}
