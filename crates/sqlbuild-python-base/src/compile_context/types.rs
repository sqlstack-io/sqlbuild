//! Public traits and type aliases of compile context.

/// One model's published `(column, type)` shape.
pub type ModelShape = (String, Vec<(String, String)>);

/// The `(column, type)` pairs each `ctx.columns` read returned, by `(kind, name)`; `None` if refused.
pub type ColumnReads =
    std::collections::BTreeMap<(String, String), Option<Vec<(String, Option<String>)>>>;
