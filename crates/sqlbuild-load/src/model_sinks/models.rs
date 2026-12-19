//! A model sink as SQLLoad checks it.

/// One model sink on one target: the SQLLoad target keys the target gives it and the model's table keys.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelSinkDeclaration {
    /// The model whose table the sink delivers.
    pub model: String,
    /// The sink's name, which SQLLoad reads as the target's.
    pub sink: String,
    /// The SQLBuild target the sink delivers on.
    pub target: String,
    /// `[targets.<target>.sinks.<sink>]` without `enabled`, as SQLLoad reads a `[targets.<sink>]` table.
    pub target_keys: toml::Table,
    /// The destination table's name.
    pub table: String,
    /// The model's table and write keys for the sink, as SQLLoad reads a table's.
    pub settings: toml::Table,
    /// The warehouse the model's table is in, which the sink reads it through, and whether it is MotherDuck's.
    pub warehouse: (sqlload::column_types::models::Warehouse, bool),
}
