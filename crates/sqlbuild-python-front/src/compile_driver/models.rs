//! Public records of compile driver.

use std::collections::BTreeMap;

use pyo3::prelude::Bound;
use pyo3::prelude::PyAny;

/// The loaded configuration of one project.
#[derive(Debug)]
pub struct ProjectConfiguration<'a, 'py> {
    pub project_dir: &'a Bound<'py, PyAny>,
    pub project_config: &'a Bound<'py, PyAny>,
    pub local_config: &'a Bound<'py, PyAny>,
}

/// The project's connections by use.
#[derive(Debug, Default)]
pub struct ConnectionRoles {
    /// The source connections, with SQLLoad's keys.
    pub sources: Vec<SourceConnection>,
    /// The SQLBuild connections, each with whether it sets `kind`.
    pub warehouses: Vec<(String, bool)>,
}

/// One source connection: its merged settings and the file that defines it.
#[derive(Debug)]
pub struct SourceConnection {
    pub name: String,
    pub file: &'static str,
    pub settings: toml::Table,
}

/// One configured target's model sinks, and the file that defines the target.
#[derive(Debug, Default)]
pub struct TargetSinks {
    pub file: &'static str,
    pub sinks: BTreeMap<String, TargetSink>,
}

/// One sink on a target: its SQLLoad target keys, whether it is on, and the files deciding each.
#[derive(Debug)]
pub struct TargetSink {
    pub settings: toml::Table,
    pub enabled: bool,
    /// The file that last set `enabled` or, without it, SQLLoad keys; else the first to set the sink.
    pub decided: &'static str,
    /// The files that set its SQLLoad keys, both joined by "and" when each sets some.
    pub file: String,
    /// The last file to set `connection`, else the first to set the sink.
    pub connection_file: &'static str,
}

/// One sink a build delivers: its SQLLoad project text, the session it reads its model through, the table or folder SQLLoad resolves it to, and the DuckDB or MotherDuck connection it writes into.
#[derive(Debug)]
pub struct SinkDelivery {
    pub project: String,
    pub session: &'static str,
    pub destination: String,
    /// The connection's name, which SQLLoad writes it through as a session, its kind, and its settings SQLBuild's adapter opens it with (`database` and `token`), its templates expanded; `None` for a destination of another kind.
    pub opened: Option<(String, String, toml::Table)>,
}

/// A sink whose existing table a plan checks for the columns its model dropped: its node name, its model, and its SQLLoad project text with the sessions it reads and writes through, none of which opens; else why that project can't be made.
#[derive(Debug)]
pub struct PlannedSinkCheck {
    pub node: String,
    pub model: String,
    pub project: Result<
        (
            String,
            std::collections::BTreeMap<
                String,
                sqlload::adapters::session::models::SessionConnection,
            >,
        ),
        String,
    >,
}
