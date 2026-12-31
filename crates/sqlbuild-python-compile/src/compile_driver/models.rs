//! Public records of compile driver.

use crate::compile_driver::_helpers::setup::model_free_locations::{
    kept_schema, model_free_locations,
};
use crate::compile_driver::_helpers::setup::targets::planner_error;
use crate::compile_driver::types::{NamedWarehouse, OwnTableLocation};
use dagnet_python::bindings::models::KeywordArguments;
use pyo3::IntoPyObjectExt;
use pyo3::prelude::Bound;
use pyo3::prelude::Py;
use pyo3::prelude::PyAny;
use pyo3::prelude::PyAnyMethods;
use pyo3::prelude::PyResult;
use pyo3::prelude::Python;
use pyo3::types::PyBool;
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_analysis::assembly::target_checks::constants::{
    PRESERVE_TARGET_VALUE, PRESERVED_NODE_RESULTS_CODE,
};
use sqlbuild_analysis::assembly::target_checks::errors::TargetError;
use sqlbuild_analysis::assembly::target_checks::main::target_error_message::target_error_message;
use sqlbuild_analysis::job_settings::models::NodeJobSettings;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_front::discovery::models::SecretPolicy;
use sqlbuild_sqltext::sql_scan::models::LexicalSyntax;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Semantic analysis cache outcome counts for one invocation.
#[derive(Debug)]
pub struct AnalysisCacheCounts {
    pub batch_hits: usize,
    pub entry_hits: usize,
    pub misses: usize,
    pub bypasses: usize,
}

/// What one full compile reports for reuse recording.
#[derive(Debug)]
pub struct CommandOutcome {
    pub exit_code: i64,
    pub compile_cache_enabled: bool,
    pub artifacts_written: bool,
    pub dag_artifact_path: Option<PathBuf>,
}

/// The arguments of one compile input attachment; unset flags are `False`, other options `None`.
#[derive(Debug)]
pub struct InputsRequest {
    pub discovered_inputs: Py<PyAny>,
    pub adapter_context: Py<PyAny>,
    pub selected_target: Option<String>,
    pub cli_vars: Py<PyAny>,
    pub run_id: Option<String>,
    pub no_sql_validation: bool,
    pub defer_model_sql_validation: bool,
    pub external_sql_reference_resolver: Py<PyAny>,
    pub resolved_connection: Py<PyAny>,
    pub no_cache: bool,
    /// Whether the compile's column lineage is rich, which held column reads infer with.
    pub rich_column_lineage: bool,
    /// Whether held column reads infer their models' columns even with SQL validation off.
    pub infer_unvalidated_columns: bool,
}

impl InputsRequest {
    /// The request `build_compile_inputs` was called with.
    pub(crate) fn read(arguments: &KeywordArguments<'_>) -> PyResult<Self> {
        Ok(Self {
            discovered_inputs: arguments.value("discovered_inputs")?.unbind(),
            adapter_context: arguments.value("adapter_context")?.unbind(),
            selected_target: arguments.value("selected_target")?.extract()?,
            cli_vars: arguments.value("cli_vars")?.unbind(),
            run_id: arguments.value("run_id")?.extract()?,
            no_sql_validation: arguments.value_or_false("no_sql_validation")?.is_truthy()?,
            defer_model_sql_validation: arguments
                .value_or_false("defer_model_sql_validation")?
                .is_truthy()?,
            external_sql_reference_resolver: arguments
                .value("external_sql_reference_resolver")?
                .unbind(),
            resolved_connection: arguments.value("resolved_connection")?.unbind(),
            no_cache: arguments.value_or_false("no_cache")?.is_truthy()?,
            rich_column_lineage: false,
            infer_unvalidated_columns: false,
        })
    }
}

/// Why a `preserve` target has no schema for SQLBuild's own tables: S105's message, code and help.
#[derive(Debug)]
pub struct OwnTablesRefusal {
    pub message: String,
    pub code: &'static str,
    pub help: String,
}

/// The active target's locations as SQLBuild resolves them (default: unset); `preserve` stays as written until `record`.
#[derive(Debug, Clone, Default)]
pub struct TargetSettingsValues {
    pub(crate) name: Option<String>,
    pub(crate) database: Option<String>,
    pub(crate) schema: Option<String>,
    pub(crate) loader_schema: Option<String>,
    /// Whether the target sets `loader_schema` itself, rather than falling back to `schema`.
    pub(crate) loader_schema_set: bool,
    pub(crate) default_schema: Option<String>,
}

impl TargetSettingsValues {
    /// The selected target's name; none without named targets.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The resolved schema managed loader data goes to.
    #[must_use]
    pub fn loader_schema(&self) -> Option<&str> {
        self.loader_schema.as_deref()
    }

    /// Python nodes' `(database, schema)` under these settings, as `model_free_locations` picks.
    pub fn node_locations<'py>(
        &self,
        adapter: &Bound<'py, PyAny>,
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
        let py: Python<'py> = adapter.py();
        self.node_locations_from(
            (
                &self.database.as_deref().into_bound_py_any(py)?,
                &self.schema.as_deref().into_bound_py_any(py)?,
            ),
            adapter,
        )
    }

    /// `node_locations` from a caller-resolved `(database, schema)`, such as `sqb load`'s, which applies CLI vars.
    pub fn node_locations_from<'py>(
        &self,
        (database, schema): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
        adapter: &Bound<'py, PyAny>,
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
        model_free_locations(
            (database.clone(), schema.clone()),
            self.default_schema.as_deref(),
            adapter,
        )
    }

    /// Loaders' `(database, schema)` for their own bookkeeping: their `loader_schema`, which defaults to the target's.
    pub fn loader_locations<'py>(
        &self,
        adapter: &Bound<'py, PyAny>,
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
        let py: Python<'py> = adapter.py();
        let schema: Option<&str> = kept_schema(self.loader_schema());
        model_free_locations(
            (
                self.database.as_deref().into_bound_py_any(py)?,
                schema.into_bound_py_any(py)?,
            ),
            None,
            adapter,
        )
    }

    /// Where SQLBuild's own tables, when placed, and loaders' results are, for readers such as history sync.
    pub fn state_places(
        &self,
        adapter: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(Option<String>, String)>> {
        let mut places = vec![self.loader_locations(adapter)?];
        if let Ok(own) = self.own_table_locations_or_refusal(adapter, "own tables")? {
            places.insert(0, own);
        }
        let mut named: Vec<(Option<String>, String)> = Vec::new();
        for (database, schema) in places {
            if let Some(schema) = schema.extract::<Option<String>>()? {
                named.push((database.extract()?, schema));
            }
        }
        Ok(named)
    }

    /// The target's `loader_schema` when it is a schema of its own: neither its `schema` nor `own_schema`.
    pub fn separate_loader_place(
        &self,
        adapter: &Bound<'_, PyAny>,
        own_schema: Option<&str>,
    ) -> PyResult<Option<(Option<String>, String)>> {
        if !self.loader_schema_set || kept_schema(self.loader_schema()).is_none() {
            return Ok(None);
        }
        let (database, schema) = self.loader_locations(adapter)?;
        let Some(schema) = schema.extract::<Option<String>>()? else {
            return Ok(None);
        };
        let shared: bool = [own_schema, self.schema.as_deref()]
            .into_iter()
            .flatten()
            .any(|other| other.eq_ignore_ascii_case(&schema));
        Ok((!shared).then_some((database.extract()?, schema)))
    }

    /// Where SQLBuild keeps its own `tables` for the target: as `node_locations` picks; raises S105 when it names none.
    pub fn own_table_locations<'py>(
        &self,
        adapter: &Bound<'py, PyAny>,
        tables: &'static str,
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
        self.own_table_locations_or_refusal(adapter, tables)?
            .map_err(|refusal| {
                planner_error(
                    adapter.py(),
                    refusal.message,
                    refusal.code,
                    Some(refusal.help),
                )
            })
    }

    /// Where SQLBuild keeps its own tables; with no place, S105 naming the tables `written` says the run writes, else None.
    pub fn own_tables_place<'py>(
        &self,
        adapter: &Bound<'py, PyAny>,
        written: impl FnOnce() -> PyResult<Option<&'static str>>,
    ) -> PyResult<Option<OwnTableLocation<'py>>> {
        if let Ok(location) = self.own_table_locations_or_refusal(adapter, "own tables")? {
            return Ok(Some(location));
        }
        match written()? {
            Some(tables) => self.own_table_locations(adapter, tables).map(Some),
            None => Ok(None),
        }
    }

    /// `own_table_locations`, with its S105 refusal returned as values for callers that report it themselves.
    pub fn own_table_locations_or_refusal<'py>(
        &self,
        adapter: &Bound<'py, PyAny>,
        tables: &'static str,
    ) -> PyResult<Result<OwnTableLocation<'py>, OwnTablesRefusal>> {
        let (database, schema) = self.node_locations(adapter)?;
        if !schema.is_none() {
            return Ok(Ok((database, schema)));
        }
        Ok(Err(OwnTablesRefusal {
            message: target_error_message(&TargetError::UnplacedOwnTables {
                target: self.name.clone(),
                adapter: native_field(adapter, "adapter_name")?.extract()?,
                tables,
                schema: self.schema.clone(),
            }),
            code: PRESERVED_NODE_RESULTS_CODE,
            help: self.name.as_deref().map_or_else(
                || {
                    "to keep SQLBuild's own tables in a schema, add a default target to \
                     sqlbuild_project.toml:\n            \
                     default_target = \"dev\"\n\n            \
                     [targets.dev]\n            \
                     default_schema = \"my_schema\""
                        .to_owned()
                },
                |target| {
                    format!(
                        "to keep SQLBuild's own tables in a schema, set this in sqlbuild_project.toml:\n            \
                         [targets.{target}]\n            \
                         default_schema = \"my_schema\""
                    )
                },
            ),
        }))
    }

    /// The `TargetSettings` record: a `preserve` location reads `None` with its flag set.
    pub fn record<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let located = |value: &Option<String>| -> PyResult<Bound<'py, PyAny>> {
            value
                .as_deref()
                .filter(|value| *value != PRESERVE_TARGET_VALUE)
                .into_bound_py_any(py)
        };
        let preserved = |value: &Option<String>| -> Bound<'py, PyAny> {
            PyBool::new(py, value.as_deref() == Some(PRESERVE_TARGET_VALUE))
                .to_owned()
                .into_any()
        };
        new_record_with(
            py,
            RecordId::TargetSettings,
            &[
                ("name", self.name.clone().into_bound_py_any(py)?),
                ("database", located(&self.database)?),
                ("schema", located(&self.schema)?),
                ("loader_schema", located(&self.loader_schema)?),
                (
                    "default_schema",
                    self.default_schema.as_deref().into_bound_py_any(py)?,
                ),
                ("database_preserved", preserved(&self.database)),
                ("schema_preserved", preserved(&self.schema)),
            ],
        )
    }

    /// The `ctx` a provider's `setup` receives in a command with these settings.
    pub fn setup_context<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        new_record_with(
            py,
            RecordId::ProviderSetupContext,
            &[("target_config", self.record(py)?)],
        )
    }
}

/// What the planned build takes from its named jobs, or nothing when it names none.
#[derive(Debug)]
pub struct PlannedJobSettings {
    pub(crate) settings: NodeJobSettings,
    /// Each function a named job's selection holds, with the job that decides whether the build creates it and its `build_functions`.
    pub(crate) function_jobs: BTreeMap<ObjectKey, (String, bool)>,
    /// The named jobs that set `ignore_audit_failures = true` for nodes they select.
    pub(crate) ignoring_jobs: Vec<String>,
    /// The named jobs that set `full_refresh = true` for models they select.
    pub(crate) refreshing_jobs: Vec<String>,
    /// Each named job with a `warehouse`: the name, and the warehouse its own nodes run on or why it is not applied.
    pub(crate) job_warehouses: BTreeMap<String, NamedWarehouse>,
    /// The nodes each audit attached to no node reads, by the audit's key.
    pub(crate) unattached_audit_reads: BTreeMap<ObjectKey, Vec<ObjectKey>>,
}

/// The functions a planned build leaves out under `build_functions = false`, and what decided it.
#[derive(Debug)]
pub struct UnbuiltFunctions {
    /// The left-out functions' keys, for the planner's selection and the error a model that calls one meets.
    pub keys: Vec<ObjectKey>,
    /// Each source that decided (`--no-functions`, `job <name>`, `target <name>`, the project) with its value.
    pub(crate) sources: BTreeMap<String, bool>,
}

/// What one project discovery reads: the project directory and the options callers may set.
#[derive(Debug)]
pub struct DiscoveryRequest {
    pub project_dir: PathBuf,
    /// Whether SQL analysis runs during discovery, or `None` to follow the project's settings.
    pub sql_analysis_enabled_override: Option<bool>,
    pub extract_output_column_locations: bool,
    pub secret_policy: SecretPolicy,
    /// Execution fingerprints are unnecessary for the private compile report.
    pub include_node_identities: bool,
}

impl DiscoveryRequest {
    /// Discovery of `project_dir` with every option at its default.
    pub fn of(project_dir: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            project_dir: project_dir.extract()?,
            sql_analysis_enabled_override: None,
            extract_output_column_locations: true,
            secret_policy: SecretPolicy::Require,
            include_node_identities: true,
        })
    }
}

/// What one compiled-project build reads: its inputs, its adapter and the options callers may set.
#[derive(Debug)]
pub struct CompiledProjectRequest {
    pub discovered_inputs: Py<PyAny>,
    pub adapter: Py<PyAny>,
    pub selected_target: Option<String>,
    pub no_sql_validation: bool,
    pub skip_column_inference: bool,
    /// Whether column lineage runs in rich mode instead of fast.
    pub rich_column_lineage: bool,
    pub cli_vars: Py<PyAny>,
    pub external_sql_reference_resolver: Py<PyAny>,
    pub resolved_connection: Py<PyAny>,
    pub analysis_selection: Py<PyAny>,
    pub prepared_target: Option<(Py<PyAny>, Py<PyAny>)>,
    /// Rules the project's SQL is authored in where they differ from the adapter's, as in replay.
    pub source_lexical_syntax: Option<LexicalSyntax>,
    /// Whether held `ctx.columns` reads infer their models' columns even with SQL validation off.
    pub infer_unvalidated_columns: bool,
}

impl CompiledProjectRequest {
    /// A build of `discovered_inputs` with `adapter` and every option at its default.
    pub fn of(discovered_inputs: &Bound<'_, PyAny>, adapter: &Bound<'_, PyAny>) -> PyResult<Self> {
        let py: Python<'_> = adapter.py();
        Ok(Self {
            discovered_inputs: discovered_inputs.clone().unbind(),
            adapter: adapter.clone().unbind(),
            selected_target: None,
            no_sql_validation: false,
            skip_column_inference: false,
            rich_column_lineage: false,
            cli_vars: py.None(),
            external_sql_reference_resolver: py.None(),
            resolved_connection: py.None(),
            analysis_selection: py.None(),
            prepared_target: None,
            source_lexical_syntax: None,
            infer_unvalidated_columns: false,
        })
    }
}
