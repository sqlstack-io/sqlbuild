/// Each listed source's name and its declared columns.
pub(super) type ListedSources =
    &'static [(&'static str, &'static [(&'static str, &'static str)])];

pub(super) struct CheckLoadTestCase {
    pub(super) description: &'static str,
    pub(super) settings: &'static str,
    pub(super) sources: ListedSources,
    /// Each listed source that sets `table:`, and that table.
    pub(super) source_tables: &'static [(&'static str, &'static str)],
    /// The `on_schema_change` every listed source declares.
    pub(super) on_schema_change: Option<&'static str>,
    pub(super) expected_result: Result<&'static str, (&'static str, &'static [&'static str])>,
}

pub(super) struct YamlLineTestCase {
    pub(super) description: &'static str,
    pub(super) contents: &'static str,
    pub(super) position: Option<usize>,
    pub(super) path: &'static [&'static str],
    pub(super) expected_line: Option<usize>,
}

pub(super) struct LoadMessageTestCase {
    pub(super) description: &'static str,
    pub(super) message: &'static str,
    pub(super) expected_message: &'static str,
}

pub(super) struct CheckLoaderTestCase {
    pub(super) description: &'static str,
    pub(super) connection: Option<&'static str>,
    pub(super) settings: &'static str,
    /// The `on_schema_change` the source it fills declares.
    pub(super) on_schema_change: Option<&'static str>,
    /// The expected table settings as TOML text, or the message.
    pub(super) expected_result: Result<&'static str, &'static str>,
}

pub(super) struct LoaderSourceTestCase {
    pub(super) description: &'static str,
    pub(super) connection: Option<&'static str>,
    pub(super) settings: &'static str,
    pub(super) expected_source: &'static str,
}

pub(super) struct DeclaredTypeTestCase {
    pub(super) description: &'static str,
    pub(super) warehouse: sqlload::column_types::models::Warehouse,
    pub(super) declared: &'static str,
    /// The type SQLLoad creates when it differs from the declared one, compared by name.
    pub(super) expected_created: Option<&'static str>,
}

pub(super) struct SqlloadColumnTypeTestCase {
    pub(super) description: &'static str,
    pub(super) warehouse: sqlload::column_types::models::Warehouse,
    pub(super) declared: &'static str,
    pub(super) expected_sqlload_type: &'static str,
}

pub(super) struct AdviceRoundTripTestCase {
    pub(super) description: &'static str,
    pub(super) warehouse: sqlload::column_types::models::Warehouse,
    /// Whether declaring the advice for each logical type creates the type SQLLoad created.
    pub(super) expected_advice_creates_exactly: bool,
}

pub(super) struct RenamedTableTestCase {
    pub(super) description: &'static str,
    pub(super) warehouse: sqlload::column_types::models::Warehouse,
    /// The table the source names.
    pub(super) table: &'static str,
    pub(super) settings: &'static str,
    /// Whether the loader fills a source, or is an intermediate loader.
    pub(super) fills_source: bool,
    /// `Ok(())`, or the message.
    pub(super) expected_result: Result<(), &'static str>,
}

pub(super) struct TargetOptionsTestCase {
    pub(super) description: &'static str,
    pub(super) expected_unaccounted: &'static [&'static str],
}

pub(super) struct TemplatedLoadCheckTestCase {
    pub(super) description: &'static str,
    /// The text of the source connection's `volume` as compile checks it.
    pub(super) volume: &'static str,
    /// Whether compile knew the value the source connection's templated `volume` reads.
    pub(super) resolved: bool,
    pub(super) expected_result: Result<(), &'static str>,
}

pub(super) struct CreatedArrayTypeTestCase {
    pub(super) description: &'static str,
    pub(super) warehouse: sqlload::column_types::models::Warehouse,
    pub(super) declared: &'static str,
    pub(super) expected_created: Option<&'static str>,
}
