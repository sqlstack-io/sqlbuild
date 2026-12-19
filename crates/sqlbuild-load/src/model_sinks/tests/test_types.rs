use sqlload::column_types::models::Warehouse;

pub(super) struct CheckModelSinkTestCase {
    pub(super) description: &'static str,
    /// The source connections, as `[connections]` holds them.
    pub(super) connections: &'static str,
    /// The sink's SQLLoad target keys.
    pub(super) target: &'static str,
    /// The model's table keys for the sink.
    pub(super) settings: &'static str,
    /// The model's warehouse, and whether it is MotherDuck's.
    pub(super) warehouse: (Warehouse, bool),
    /// Whether SQLLoad accepts the sink.
    pub(super) expected_success: bool,
    /// A fragment of SQLLoad's message; empty when it accepts the sink.
    pub(super) expected_fragment: &'static str,
}
