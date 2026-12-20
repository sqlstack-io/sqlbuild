//! A model's semantic declarations: its dimensions, metrics and the entities it joins through.

/// What one model's `semantic (...)` block declares, with its inherited entities.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SemanticModel {
    pub default_time_dimension: Option<TimeDimension>,
    pub dimensions: Vec<SemanticDimension>,
    pub metrics: Vec<SemanticMetric>,
    pub entities: Vec<SemanticEntity>,
}

/// The column metrics are aggregated over in time, and its default granularity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeDimension {
    pub column: String,
    pub granularity: Option<String>,
}

/// One dimension: a column, or a SQL expression named by `name`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SemanticDimension {
    pub name: String,
    pub expr: Option<String>,
    pub description: Option<String>,
}

/// One metric with its optional row filter and description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SemanticMetric {
    pub name: String,
    pub kind: MetricKind,
    pub filter: Option<String>,
    pub description: Option<String>,
}

/// How a metric is computed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MetricKind {
    /// An aggregation, such as `sum`, of a column or SQL expression.
    Aggregation { agg: String, expr: String },
    /// A SQL expression over other metrics, such as a ratio.
    Derived { expr: String },
    /// Another metric shifted in time, such as `-1 year`.
    Offset { metric: String, time_shift: String },
}

/// How an entity identifies rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityKind {
    /// The model's primary key: one row per value.
    Primary,
    /// A foreign key to another model's entity.
    Foreign,
    /// A snapshot's unique key, valid from one column's time until another's.
    Natural,
}

/// One entity a model joins through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SemanticEntity {
    pub name: String,
    pub kind: EntityKind,
    pub columns: Vec<String>,
    /// A foreign entity's target call, such as `__ref("customers")`, and the target's columns.
    pub target: Option<(String, Vec<String>)>,
    /// A natural entity's valid-from and valid-to columns.
    pub validity: Option<(String, String)>,
}

/// The snapshot settings of a model, read from its config.
#[derive(Clone, Copy, Debug)]
pub struct SnapshotNodes<N> {
    pub materialized: N,
    pub unique_key: N,
    pub valid_from_column: N,
    pub valid_to_column: N,
}

/// A header's semantic block and the columns the header declares, each with its type when declared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeaderSemantics {
    pub model: SemanticModel,
    /// The header's `description`, when it is text.
    pub description: Option<String>,
    pub columns: Vec<(String, Option<String>)>,
}
