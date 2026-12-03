//! Native semantic metadata checks: config references, cursors, function calls and SQL tests.

use std::collections::HashMap;
use std::sync::Arc;

use pyo3::IntoPyObjectExt;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::types::{PyBool, PyDict, PyDictMethods, PyFloat, PyInt, PyList, PyString, PyTuple};
use sqlbuild_analysis::semantic_checks::main::check_semantic_metadata::check_semantic_metadata;
use sqlbuild_analysis::semantic_checks::models::{
    AuditValue, ContractFixture, MetadataAudit, MetadataFinding, MetadataFunction, MetadataModel,
    MetadataRequest, MetadataScenario, MetadataSource, MetadataSqlTest, ModelMetadataFindings,
};
use sqlbuild_analysis::semantic_validation::models as validation;
use sqlbuild_model_config::header_metadata::constants::ACCEPTED_VALUES_ARGUMENT;

use crate::semantic_checks::_helpers::recovery::failures::semantic_error;
use crate::semantic_checks::_helpers::recovery::type_recovery::items;
use crate::semantic_checks::_helpers::session::inputs::column_names;
use crate::semantic_checks::_helpers::session::inputs::query_columns;
use crate::semantic_checks::_helpers::session::inputs::resource_sql_diagnostics;
use crate::semantic_checks::_helpers::session::inputs::sql_test_columns;
use crate::semantic_checks::_helpers::session::stage_objects::StageClasses;
use sqlbuild_model_config::config_values::models::ConfigNode;
use sqlbuild_project::models::ModelMetadataTexts;
use sqlbuild_python_base::boundary::main::compiler_error::compiler_error;
use sqlbuild_python_base::records::main::construct::record_class::record_class;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::mapping_get::mapping_get;
use sqlbuild_python_base::records::main::fields::mapping_items::mapping_items;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_base::types::CompilerDetach;
use sqlbuild_python_front::model_config::models::AuditInstance;
use sqlbuild_python_front::model_config::types::HeaderValue;
use sqlbuild_python_front::model_config::types::PyConfigNode;
use sqlbuild_python_front::sql_test_glue::main::prefixed_ctes::prefixed_ctes;
use sqlbuild_python_project::compiled_views::main::compiled_models::binding_validated::binding_validated;
use sqlbuild_python_project::compiled_views::models::NativeCompiledModel;
use sqlbuild_python_project::resource_views::main::resource_reads::schema_entry::schema_entry;
use sqlbuild_python_project::semantic_shapes::main::project_shapes::project_shapes;

/// `SqlReferenceKind.UDF` and `SqlReferenceKind.TABLE_FUNCTION` values.
const FUNCTION_REFERENCE_KINDS: [&str; 2] = ["udf", "table_fn"];
const METADATA_CONFIG_KEYS: [&str; 5] = [
    "unique_key",
    "replace_key",
    "cursor",
    "partition_column",
    "row_diff_exclude_columns",
];
const ENFORCED_CONTRACT: &str = "enforced";
const REF_FIXTURE_PREFIX: &str = "__ref__";

/// `[(relation, [(column, value)])]` in Python's order.
pub(crate) type ShapeRows = Vec<(String, Vec<(String, String)>)>;
/// `(key, names)` pairs in Python's order.
type NamesRow = (String, Vec<String>);

/// The relations the metadata request reads, kept for building its diagnostics.
struct MetadataInputs<'py> {
    shapes: Bound<'py, PyAny>,
    models: Vec<Bound<'py, PyAny>>,
    sources: Vec<Bound<'py, PyAny>>,
    tests: Vec<Bound<'py, PyAny>>,
}

/// The project's semantic metadata diagnostics, then its resource SQL diagnostics when asked.
pub(crate) fn metadata_diagnostics<'py>(
    classes: &StageClasses<'py>,
    (project, profile): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    resource_sql_analysis: bool,
    catalog: &validation::ProjectCatalog,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let py: Python<'py> = classes.py();
    if !native_field(&native_field(project, "settings")?, "sql_analysis")?.is_truthy()? {
        return Ok(Vec::new());
    }
    let (inputs, request) = metadata_request(classes, project, profile)?;
    let outcome = py
        .compiler_detach(|| Ok(check_semantic_metadata(&request, catalog)))
        .map_err(compiler_error)?
        .map_err(|failure| semantic_error(&failure))?;
    let dialect: Bound<'py, PyAny> = native_field(profile, "sql_analysis_dialect")?;
    for type_sql in &outcome.fallback_types {
        let _ = classes.call(
            &classes.normalize_type,
            &[
                ("type_sql", &PyString::new(py, type_sql).into_any()),
                ("dialect", &dialect),
            ],
        )?;
    }
    let mut diagnostics: Vec<Bound<'py, PyAny>> = Vec::new();
    for (model, findings) in inputs.models.iter().zip(outcome.models) {
        if checked(classes, model)? {
            diagnostics.extend(model_diagnostics(classes, model, findings)?);
        }
    }
    let loaders: HashMap<String, Bound<'py, PyAny>> = loader_files(project)?;
    for (index, finding) in outcome.sources {
        let source: &Bound<'py, PyAny> = &inputs.sources[index];
        let path: Bound<'py, PyAny> =
            native_field(&cursor_file(source, &loaders)?, "relative_path")?;
        diagnostics.push(diagnostic(
            classes,
            finding,
            (&classes.source_resource, &native_field(source, "name")?),
            (&path, None),
        )?);
    }
    for (index, finding, end_column) in outcome.sql_tests {
        diagnostics.push(located_diagnostic(
            classes,
            (
                &classes.sql_test_resource,
                &inputs.tests[index],
                "test_file",
            ),
            finding,
            end_column,
        )?);
    }
    let scenarios: Vec<Bound<'py, PyAny>> = items(&native_field(project, "sql_scenarios")?)?;
    let scenario_resource: Bound<'py, PyAny> = native_field(
        &record_class(py, RecordId::CompiledResourceType)?,
        "SQL_SCENARIO",
    )?;
    for (index, finding, end_column) in outcome.scenarios {
        diagnostics.push(located_diagnostic(
            classes,
            (&scenario_resource, &scenarios[index], "scenario_file"),
            finding,
            end_column,
        )?);
    }
    if resource_sql_analysis {
        let resource: Bound<'py, PyAny> =
            resource_sql_diagnostics(project, &inputs.shapes, profile)?;
        diagnostics.extend(items(&resource)?);
    }
    Ok(diagnostics)
}

fn metadata_request<'py>(
    classes: &StageClasses<'py>,
    project: &Bound<'py, PyAny>,
    profile: &Bound<'py, PyAny>,
) -> PyResult<(MetadataInputs<'py>, MetadataRequest)> {
    let shapes: Bound<'py, PyAny> = project_shapes(project, Some(profile.clone()))?.into_any();
    let mut tests: Vec<Bound<'py, PyAny>> = Vec::new();
    for test in native_field(project, "sql_tests")?.try_iter()? {
        let test: Bound<'py, PyAny> = test?;
        if native_field(&test, "payload")?.is_instance(&classes.model_test_payload)? {
            tests.push(test);
        }
    }
    let columns_by_sql: Bound<'py, PyAny> =
        sql_test_columns(project, profile, &classes.model_test_payload)?.into_any();
    let functions: Vec<MetadataFunction> = metadata_functions(project)?;
    let sources: Vec<Bound<'py, PyAny>> = items(&native_field(project, "sources")?)?;
    let (files, contents) = file_contents(classes.py(), &sources, &tests)?;
    let models: Vec<Bound<'py, PyAny>> = items(&native_field(project, "models")?)?;
    let scenarios: Vec<Bound<'py, PyAny>> = items(&native_field(project, "sql_scenarios")?)?;
    let metadata_scenarios: Vec<MetadataScenario> =
        metadata_scenarios(&scenarios, &models, profile)?;
    let mut metadata_models: Vec<MetadataModel> = Vec::with_capacity(models.len());
    for model in &models {
        metadata_models.push(metadata_model(classes, model)?);
    }
    let loaders: HashMap<String, Bound<'py, PyAny>> = loader_files(project)?;
    let mut metadata_sources: Vec<MetadataSource> = Vec::with_capacity(sources.len());
    for source in &sources {
        let cursor: Bound<'py, PyAny> =
            native_field(&native_field(source, "source_entry")?, "cursor_column")?;
        let file: Bound<'py, PyAny> = cursor_file(source, &loaders)?;
        let text: Arc<str> = match files.get_item(native_field(&file, "file_path")?)? {
            Some(index) => contents[index.extract::<usize>()?].clone(),
            None => Arc::from(loader_text(&file)?),
        };
        metadata_sources.push(MetadataSource {
            name: native_field(source, "name")?.extract()?,
            cursor_column: if cursor.is_truthy()? {
                Some(cursor.extract()?)
            } else {
                None
            },
            contents: text,
        });
    }
    let mut metadata_tests: Vec<MetadataSqlTest> = Vec::with_capacity(tests.len());
    for test in &tests {
        let index: usize = file_index(&files, &native_field(test, "test_file")?)?;
        metadata_tests.push(MetadataSqlTest {
            contents: contents[index].clone(),
            ctes: test_ctes(&native_field(test, "payload")?, &columns_by_sql)?,
        });
    }
    let request = MetadataRequest {
        dialect: native_field(profile, "sql_analysis_dialect")?.extract()?,
        quoted_ignore_case: native_field(profile, "quoted_identifiers_ignore_case")?.extract()?,
        return_types: pairs(&native_field(profile, "function_return_types")?)?,
        functions,
        shapes: shape_rows(&shapes)?,
        models: metadata_models,
        sources: metadata_sources,
        sql_tests: metadata_tests,
        scenarios: metadata_scenarios,
    };
    let inputs = MetadataInputs {
        shapes,
        models,
        sources,
        tests,
    };
    Ok((inputs, request))
}

/// Declared functions by `name.casefold()`, the last declaration winning in the first's place.
fn metadata_functions(project: &Bound<'_, PyAny>) -> PyResult<Vec<MetadataFunction>> {
    let functions: Bound<'_, PyDict> = PyDict::new(project.py());
    for function in native_field(project, "functions")?.try_iter()? {
        let function: Bound<'_, PyAny> = function?;
        functions.set_item(
            native_field(&function, "name")?.call_method0("casefold")?,
            &function,
        )?;
    }
    let mut metadata: Vec<MetadataFunction> = Vec::with_capacity(functions.len());
    for (key, function) in functions.iter() {
        let mut arguments: Vec<(String, String)> = Vec::new();
        for argument in native_field(&function, "arguments")?.try_iter()? {
            let argument: Bound<'_, PyAny> = argument?;
            arguments.push((
                native_field(&argument, "name")?.extract()?,
                native_field(&argument, "type")?.extract()?,
            ));
        }
        metadata.push(MetadataFunction {
            key: key.extract()?,
            arguments,
        });
    }
    Ok(metadata)
}

/// Each loader function by name, which sets the cursor of the source it fills.
fn loader_files<'py>(project: &Bound<'py, PyAny>) -> PyResult<HashMap<String, Bound<'py, PyAny>>> {
    let mut loaders: HashMap<String, Bound<'py, PyAny>> = HashMap::new();
    for loader in native_field(project, "loader_functions")?.try_iter()? {
        let loader: Bound<'py, PyAny> = loader?;
        loaders.insert(native_field(&loader, "name")?.extract()?, loader);
    }
    Ok(loaders)
}

/// The file that sets `source`'s cursor: the `@loader` that fills it, else its sources file.
fn cursor_file<'py>(
    source: &Bound<'py, PyAny>,
    loaders: &HashMap<String, Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let loader: Option<String> =
        native_field(&native_field(source, "source_entry")?, "loader")?.extract()?;
    match loader.as_ref().and_then(|name| loaders.get(name)) {
        Some(loader) => Ok(loader.clone()),
        None => native_field(source, "source_file"),
    }
}

/// The text of the Python file `loader` is defined in.
fn loader_text(loader: &Bound<'_, PyAny>) -> PyResult<String> {
    let path: std::path::PathBuf = native_field(loader, "file_path")?.extract()?;
    std::fs::read_to_string(&path).map_err(PyErr::from)
}

/// Each distinct file path's index and the text its first resource carries.
fn file_contents<'py>(
    py: Python<'py>,
    sources: &[Bound<'py, PyAny>],
    tests: &[Bound<'py, PyAny>],
) -> PyResult<(Bound<'py, PyDict>, Vec<Arc<str>>)> {
    let file_texts: Bound<'py, PyDict> = PyDict::new(py);
    for file in sources
        .iter()
        .map(|source| native_field(source, "source_file"))
        .chain(tests.iter().map(|test| native_field(test, "test_file")))
    {
        let file: Bound<'py, PyAny> = file?;
        let path: Bound<'py, PyAny> = native_field(&file, "file_path")?;
        if !file_texts.contains(&path)? {
            file_texts.set_item(path, native_field(&file, "contents")?)?;
        }
    }
    let files: Bound<'py, PyDict> = PyDict::new(py);
    let mut contents: Vec<Arc<str>> = Vec::with_capacity(file_texts.len());
    for (index, (path, text)) in file_texts.iter().enumerate() {
        files.set_item(path, index)?;
        contents.push(Arc::from(text.extract::<String>()?));
    }
    Ok((files, contents))
}

fn file_index(files: &Bound<'_, PyDict>, file: &Bound<'_, PyAny>) -> PyResult<usize> {
    files
        .as_any()
        .get_item(native_field(file, "file_path")?)?
        .extract()
}

/// Each scenario's ref fixtures of models with an enforced contract, with their typed columns.
fn metadata_scenarios<'py>(
    scenarios: &[Bound<'py, PyAny>],
    models: &[Bound<'py, PyAny>],
    profile: &Bound<'py, PyAny>,
) -> PyResult<Vec<MetadataScenario>> {
    let py: Python<'py> = profile.py();
    let mut contracts: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for model in models {
        let values: Bound<'py, PyAny> = native_field(&native_field(model, "config")?, "values")?;
        if mapping_get(&values, "contract")?.eq(ENFORCED_CONTRACT)? {
            contracts.insert(
                native_field(model, "name")?.extract()?,
                contract_columns(model)?,
            );
        }
    }
    let bodies: Bound<'py, PyDict> = PyDict::new(py);
    let mut fixtures: Vec<Vec<(String, Bound<'py, PyAny>)>> = Vec::with_capacity(scenarios.len());
    for scenario in scenarios {
        let mut found: Vec<(String, Bound<'py, PyAny>)> = Vec::new();
        let ctes: Bound<'py, PyDict> = prefixed_ctes(
            &native_field(scenario, "authored_ctes")?,
            REF_FIXTURE_PREFIX,
        )?;
        for (name, sql) in ctes.iter() {
            let name: String = name.extract()?;
            if contracts.contains_key(&name) {
                bodies.set_item(&sql, py.None())?;
                found.push((name, sql));
            }
        }
        fixtures.push(found);
    }
    let columns: Bound<'py, PyDict> = query_columns(profile, &bodies)?;
    let mut metadata: Vec<MetadataScenario> = Vec::with_capacity(scenarios.len());
    for (scenario, found) in scenarios.iter().zip(fixtures) {
        let mut contract_fixtures: Vec<ContractFixture> = Vec::with_capacity(found.len());
        for (name, sql) in found {
            contract_fixtures.push(ContractFixture {
                cte_name: format!("{REF_FIXTURE_PREFIX}{name}"),
                columns: typed_columns(&columns.as_any().get_item(&sql)?)?,
                contract: contracts.get(&name).cloned().unwrap_or_default(),
                model: name,
            });
        }
        let file: Bound<'py, PyAny> = native_field(scenario, "scenario_file")?;
        let contents: String = native_field(&file, "contents")?.extract()?;
        let body: String = native_field(&file, "sql_body")?.extract()?;
        let body_start: usize = contents
            .find(&body)
            .map_or(0, |start| contents[..start].chars().count());
        metadata.push(MetadataScenario {
            contents: Arc::from(contents),
            body_start,
            fixtures: contract_fixtures,
        });
    }
    Ok(metadata)
}

/// A model's declared schema columns that have a type, as `(name, type)`.
fn contract_columns(model: &Bound<'_, PyAny>) -> PyResult<Vec<(String, String)>> {
    let entry: Bound<'_, PyAny> = schema_entry(model)?;
    if entry.is_none() {
        return Ok(Vec::new());
    }
    let mut columns: Vec<(String, String)> = Vec::new();
    for column in native_field(&entry, "columns")?.try_iter()? {
        let column: Bound<'_, PyAny> = column?;
        if let Some(column_type) = text(&native_field(&column, "type")?)? {
            columns.push((native_field(&column, "name")?.extract()?, column_type));
        }
    }
    Ok(columns)
}

/// Inferred columns that have a type, as `(name, type)`; none when inference failed.
fn typed_columns(inferred: &Bound<'_, PyAny>) -> PyResult<Vec<(String, String)>> {
    let mut columns: Vec<(String, String)> = Vec::new();
    if inferred.is_none() {
        return Ok(columns);
    }
    for column in inferred.try_iter()? {
        let column: Bound<'_, PyAny> = column?;
        if let Some(column_type) = text(&native_field(&column, "type")?)? {
            columns.push((native_field(&column, "name")?.extract()?, column_type));
        }
    }
    Ok(columns)
}

/// Each authored and expected CTE's name with the columns its body infers.
fn test_ctes(
    payload: &Bound<'_, PyAny>,
    columns_by_sql: &Bound<'_, PyAny>,
) -> PyResult<Vec<NamesRow>> {
    let mut ctes: Vec<NamesRow> = Vec::new();
    for cte in native_field(payload, "authored_ctes")?
        .try_iter()?
        .chain(native_field(payload, "expected_ctes")?.try_iter()?)
    {
        let cte: Bound<'_, PyAny> = cte?;
        ctes.push((
            native_field(&cte, "name")?.extract()?,
            columns_by_sql
                .get_item(native_field(&cte, "sql_body")?)?
                .try_iter()?
                .map(|name| name?.extract())
                .collect::<PyResult<_>>()?,
        ));
    }
    Ok(ctes)
}

/// A checked model's function errors, then its audit findings, then its reference errors.
fn model_diagnostics<'py>(
    classes: &StageClasses<'py>,
    model: &Bound<'py, PyAny>,
    findings: ModelMetadataFindings,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let mut diagnostics: Vec<Bound<'py, PyAny>> = Vec::new();
    for finding in findings.functions {
        diagnostics.push(model_error(
            classes,
            model,
            &finding_row(&finding),
            &classes.error,
        )?);
    }
    for audit in findings.audits {
        let severity: &Bound<'py, PyAny> = if audit.is_error {
            &classes.error
        } else {
            &classes.warning
        };
        let row: FindingRow<'_> = FindingRow {
            code: &audit.code,
            message: &audit.message,
            line: audit.line,
            column: audit.column,
        };
        diagnostics.push(model_error(classes, model, &row, severity)?);
    }
    for finding in findings.references {
        diagnostics.push(model_error(
            classes,
            model,
            &finding_row(&finding),
            &classes.error,
        )?);
    }
    Ok(diagnostics)
}

fn located_diagnostic<'py>(
    classes: &StageClasses<'py>,
    (resource_type, resource, file_field): (&Bound<'py, PyAny>, &Bound<'py, PyAny>, &str),
    finding: MetadataFinding,
    end_column: i64,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = classes.py();
    let path: Bound<'py, PyAny> =
        native_field(&native_field(resource, file_field)?, "relative_path")?;
    let location: Bound<'py, PyAny> = classes.call(
        &classes.location,
        &[
            ("path", &path),
            ("line", &finding.line.into_bound_py_any(py)?),
            ("column", &finding.column.into_bound_py_any(py)?),
            ("end_line", &finding.line.into_bound_py_any(py)?),
            ("end_column", &end_column.into_bound_py_any(py)?),
        ],
    )?;
    diagnostic(
        classes,
        finding,
        (resource_type, &native_field(resource, "name")?),
        (&path, Some(&location)),
    )
}

/// `{name: {column: value}}` as ordered rows.
pub(crate) fn shape_rows(shapes: &Bound<'_, PyAny>) -> PyResult<ShapeRows> {
    let mut rows: ShapeRows = Vec::new();
    for item in mapping_items(shapes)?.try_iter()? {
        let (name, columns): (String, Bound<'_, PyAny>) = item?.extract()?;
        rows.push((name, pairs(&columns)?));
    }
    Ok(rows)
}

/// A `{key: value}` text mapping's items in order.
fn pairs(mapping: &Bound<'_, PyAny>) -> PyResult<Vec<(String, String)>> {
    mapping_items(mapping)?
        .try_iter()?
        .map(|item| item?.extract())
        .collect()
}

/// The code, message, line and column of one finding.
struct FindingRow<'a> {
    code: &'a str,
    message: &'a str,
    line: i64,
    column: i64,
}

fn finding_row(finding: &MetadataFinding) -> FindingRow<'_> {
    FindingRow {
        code: finding.code,
        message: &finding.message,
        line: finding.line,
        column: finding.column,
    }
}

fn model_error<'py>(
    classes: &StageClasses<'py>,
    model: &Bound<'py, PyAny>,
    &FindingRow {
        code,
        message,
        line,
        column,
    }: &FindingRow<'_>,
    severity: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = classes.py();
    classes.call(
        &classes.diagnostic,
        &[
            ("phase", &classes.compile_phase),
            ("severity", severity),
            ("code", &PyString::new(py, code).into_any()),
            ("message", &PyString::new(py, message).into_any()),
            ("resource_type", &classes.model_resource),
            ("resource_name", &native_field(model, "name")?),
            ("path", &native_field(model, "relative_path")?),
            ("line", &line.into_bound_py_any(py)?),
            ("column", &column.into_bound_py_any(py)?),
        ],
    )
}

fn diagnostic<'py>(
    classes: &StageClasses<'py>,
    finding: MetadataFinding,
    (resource_type, resource_name): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (path, location): (&Bound<'py, PyAny>, Option<&Bound<'py, PyAny>>),
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = classes.py();
    let code: Bound<'py, PyAny> = PyString::new(py, finding.code).into_any();
    let message: Bound<'py, PyAny> = PyString::new(py, &finding.message).into_any();
    let line: Bound<'py, PyAny> = finding.line.into_bound_py_any(py)?;
    let column: Bound<'py, PyAny> = finding.column.into_bound_py_any(py)?;
    let mut arguments: Vec<(&str, &Bound<'py, PyAny>)> = vec![
        ("phase", &classes.compile_phase),
        ("severity", &classes.error),
        ("code", &code),
        ("message", &message),
        ("resource_type", resource_type),
        ("resource_name", resource_name),
        ("path", path),
        ("line", &line),
        ("column", &column),
    ];
    if let Some(location) = location {
        arguments.push(("location", location));
    }
    classes.call(&classes.diagnostic, &arguments)
}

/// Python's `config.get(sql_analysis) is not False and model.binding_validated`.
fn checked(classes: &StageClasses<'_>, model: &Bound<'_, PyAny>) -> PyResult<bool> {
    let opted: Bound<'_, PyAny> = native_field(&native_field(model, "config")?, "values")?
        .call_method1("get", (&classes.sql_analysis_key,))?;
    if opted.is(PyBool::new(model.py(), false)) {
        return Ok(false);
    }
    binding_validated(model)
}

fn text(value: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    if value.is_instance_of::<PyString>() {
        return Ok(Some(value.extract()?));
    }
    Ok(None)
}

fn metadata_model(classes: &StageClasses<'_>, model: &Bound<'_, PyAny>) -> PyResult<MetadataModel> {
    let values: Bound<'_, PyAny> = native_field(&native_field(model, "config")?, "values")?;
    let get = |key: &str| mapping_get(&values, key);
    let mut references: Vec<NamesRow> = Vec::new();
    for key in METADATA_CONFIG_KEYS {
        references.push((key.to_owned(), column_names(&get(key)?)?));
    }
    let custom: Bound<'_, PyAny> = get("config")?;
    if custom.is_instance_of::<PyDict>() {
        let partition: Bound<'_, PyAny> = mapping_get(&custom, "partition_column")?;
        references.push(("partition_column".to_owned(), column_names(&partition)?));
    }
    let tolerances: Bound<'_, PyAny> = get("row_diff_tolerances")?;
    if tolerances.is_instance_of::<PyDict>() {
        let by_column: Bound<'_, PyAny> = mapping_get(&tolerances, "by_column")?;
        if by_column.is_instance_of::<PyDict>() {
            let names: Vec<String> = by_column
                .try_iter()?
                .map(|name| name?.str()?.extract())
                .collect::<PyResult<_>>()?;
            references.push(("row_diff_tolerances".to_owned(), names));
        }
    }
    let cursor_inputs: Bound<'_, PyAny> = get("cursor_inputs")?;
    let mut upstreams: Vec<NamesRow> = Vec::new();
    if cursor_inputs.is_instance_of::<PyDict>() {
        for item in mapping_items(&cursor_inputs)?.try_iter()? {
            let (upstream, columns): (Bound<'_, PyAny>, Bound<'_, PyAny>) = item?.extract()?;
            upstreams.push((upstream.str()?.extract()?, column_names(&columns)?));
        }
    }
    let ModelMetadataTexts {
        name,
        query_sql,
        authored_sql,
        calls_functions,
    } = match model.cast::<NativeCompiledModel>() {
        Ok(native) => native
            .get()
            .metadata_texts(model.py(), &FUNCTION_REFERENCE_KINDS)?,
        Err(_) => {
            let mut calls_functions: bool = false;
            for reference in native_field(model, "references")?.try_iter()? {
                let kind: Bound<'_, PyAny> = native_field(&reference?, "ref_kind")?;
                if kind.eq(&classes.udf_kind)? || kind.eq(&classes.table_function_kind)? {
                    calls_functions = true;
                    break;
                }
            }
            ModelMetadataTexts {
                name: native_field(model, "name")?.extract()?,
                query_sql: native_field(model, "query_sql")?.extract()?,
                authored_sql: native_field(model, "authored_sql")?.extract()?,
                calls_functions,
            }
        }
    };
    Ok(MetadataModel {
        name,
        query_sql,
        authored_sql,
        checked: checked(classes, model)?,
        calls_functions,
        references,
        cursor_inputs: upstreams,
        cursor: text(&get("cursor")?)?,
        cursor_type: text(&get("cursor_type")?)?,
        audits: metadata_audits(model)?,
    })
}

fn metadata_audits(model: &Bound<'_, PyAny>) -> PyResult<Vec<MetadataAudit>> {
    let py: Python<'_> = model.py();
    let mut attached: Vec<(Option<String>, AuditInstance<'_>)> = Vec::new();
    match model.cast::<NativeCompiledModel>() {
        Ok(view) => {
            let Some((entry_audits, columns, audited)) =
                view.get().schema_audits_and_columns(py)?
            else {
                return Ok(Vec::new());
            };
            for audit in entry_audits.instances(py) {
                attached.push((None, audit));
            }
            for (index, name) in audited {
                for audit in columns.specs[index].audit_instances(py)? {
                    attached.push((Some(name.clone()), audit));
                }
            }
        }
        Err(_) => {
            let entry: Bound<'_, PyAny> = native_field(model, "schema_entry")?;
            if entry.is_none() {
                return Ok(Vec::new());
            }
            for audit in native_field(&entry, "audits")?.try_iter()? {
                attached.push((None, AuditInstance::Python(audit?)));
            }
            for column in native_field(&entry, "columns")?.try_iter()? {
                let column: Bound<'_, PyAny> = column?;
                let name: String = native_field(&column, "name")?.extract()?;
                for audit in native_field(&column, "audits")?.try_iter()? {
                    attached.push((Some(name.clone()), AuditInstance::Python(audit?)));
                }
            }
        }
    }
    let empty: Bound<'_, PyAny> = PyString::new(py, "").into_any();
    let mut audits: Vec<MetadataAudit> = Vec::with_capacity(attached.len());
    for (column, audit) in attached {
        let values = audit_values(py, &audit)?;
        audits.push(MetadataAudit {
            column,
            definition: audit.field("definition_name")?.extract()?,
            expression: text(
                &audit
                    .argument("expression")?
                    .unwrap_or_else(|| py.None().into_bound(py)),
            )?,
            target: audit
                .argument("to")?
                .unwrap_or_else(|| empty.clone())
                .str()?
                .extract()?,
            field: audit
                .argument("field")?
                .unwrap_or_else(|| empty.clone())
                .str()?
                .extract()?,
            values,
        });
    }
    Ok(audits)
}

fn audit_values(py: Python<'_>, audit: &AuditInstance<'_>) -> PyResult<Option<Vec<AuditValue>>> {
    if let AuditInstance::Native(spec, _) = audit {
        for (key, value) in &spec.arguments {
            match key {
                ConfigNode::Str(key) if key == ACCEPTED_VALUES_ARGUMENT => {}
                ConfigNode::Host(_) => break,
                _ => continue,
            }
            match value {
                ConfigNode::List(values) | ConfigNode::Tuple(values) => {
                    return values
                        .iter()
                        .map(|value| config_audit_value(py, value))
                        .collect::<PyResult<_>>()
                        .map(Some);
                }
                ConfigNode::Host(_) => break,
                _ => return Ok(None),
            }
        }
    }
    let Some(values) = audit.argument("values")? else {
        return Ok(None);
    };
    if values.is_instance_of::<PyList>() || values.is_instance_of::<PyTuple>() {
        values
            .try_iter()?
            .map(|value| audit_value(&value?))
            .collect::<PyResult<_>>()
            .map(Some)
    } else {
        Ok(None)
    }
}

fn config_audit_value(py: Python<'_>, value: &PyConfigNode) -> PyResult<AuditValue> {
    Ok(match value {
        ConfigNode::Null => AuditValue::Null,
        ConfigNode::Bool(value) => AuditValue::Bool(*value),
        ConfigNode::Int(value) => AuditValue::Number(value.to_string()),
        ConfigNode::Str(value) => AuditValue::Text(value.clone()),
        ConfigNode::Float(_) | ConfigNode::Host(_) => return audit_value(&value.object(py)?),
        _ => AuditValue::Other,
    })
}

/// An accepted value by Python type: null, bool, number, text or other.
fn audit_value(value: &Bound<'_, PyAny>) -> PyResult<AuditValue> {
    if value.is_none() {
        return Ok(AuditValue::Null);
    }
    if value.is_instance_of::<PyBool>() {
        return Ok(AuditValue::Bool(value.is_truthy()?));
    }
    if value.is_instance_of::<PyInt>() || value.is_instance_of::<PyFloat>() {
        return Ok(AuditValue::Number(value.str()?.extract()?));
    }
    if value.is_instance_of::<PyString>() {
        return Ok(AuditValue::Text(value.extract()?));
    }
    Ok(AuditValue::Other)
}
