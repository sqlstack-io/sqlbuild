//! The compile output phases: manifest, DAG artifact and compiled artifacts.

use crate::compile_driver::main::stages::elapsed_ms::elapsed_ms;
use crate::compile_driver::main::stages::monotonic::monotonic;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::PyTuple;
use pyo3::{IntoPyObject, IntoPyObjectExt};
use sqlbuild_python_base::build_progress::models::PhaseProgress;
use std::collections::HashMap;

use crate::compile_command::main::artifacts::planning_error_diagnostic::planning_error_diagnostic;
use crate::compile_command::main::artifacts::write_static_target::write_static_target;
use crate::compile_command::models::ArtifactBatch;
use crate::compile_command::models::Prepared;
use crate::compile_command::types::ArtifactRecorder;
use crate::dag_artifact::main::build_dag_json::build_dag_json;
use crate::manifest::main::build_manifest::build_manifest;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::boundary::main::imported::imported;
use sqlbuild_python_base::boundary::models::Status;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_front::contracts::main::resolve_effective_adapter_name::resolve_effective_adapter_name;
use sqlbuild_python_project::graph::main::python_nodes::python_node_graph::python_node_graph;

const EMPTY_DAG_PATH: &str = "";
const TARGET_DIRECTORY: &str = "target";
const DEFAULT_DAG_FILE: &str = "sqlbuild_dag.json";
/// The phase that builds the manifest, as progress names it.
const MANIFEST_PHASE: &str = "Manifest";
/// The phase that writes the DAG artifact, as progress names it.
const DAG_PHASE: &str = "DAG artifact";
/// The phase that writes the compiled artifacts, as progress names it.
const ARTIFACTS_PHASE: &str = "Compiled artifacts";

/// `project_dir / "target"`.
pub(crate) fn target_dir<'py>(project_dir: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    project_dir.call_method1("__truediv__", (TARGET_DIRECTORY,))
}

/// The manifest payload, when requested.
pub(crate) fn manifest_payload<'py>(
    requested: bool,
    analysis: &Bound<'py, PyAny>,
    status: &Status<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = analysis.py();
    if !requested {
        return Ok(py.None().into_bound(py));
    }
    let started: f64 = monotonic(py)?;
    status.phase(PhaseProgress::started(MANIFEST_PHASE))?;
    let build = || -> PyResult<Bound<'py, PyAny>> {
        let discovered: Bound<'py, PyAny> = native_field(analysis, "discovered_inputs")?;
        let project_config: Bound<'py, PyAny> = native_field(&discovered, "project_config")?;
        let graph: Bound<'py, PyAny> = native_field(analysis, "graph")?;
        let adapter_type: Bound<'py, PyAny> = resolve_effective_adapter_name(
            &project_config,
            &native_field(&discovered, "local_config")?,
        )?;
        Ok(build_manifest(
            (
                &native_field(&graph, "project")?,
                &py.None().into_bound(py),
                &discovered,
            ),
            (
                native_field(&project_config, "name")?.extract()?,
                adapter_type.extract()?,
            ),
            native_field(&graph, "native")?.cast()?,
        )?
        .into_bound(py)
        .into_any())
    };
    let built: PyResult<Bound<'py, PyAny>> = build();
    let payload: Bound<'py, PyAny> =
        status.failed_on_error((MANIFEST_PHASE, monotonic(py)? - started), built)?;
    status.phase(PhaseProgress::ended(
        MANIFEST_PHASE,
        monotonic(py)? - started,
        String::new(),
    ))?;
    Ok(payload)
}

/// The DAG artifact path a `--dag` value names, resolved against the project.
pub(crate) fn resolved_dag_path<'py>(
    project_dir: &Bound<'py, PyAny>,
    dag_path: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = project_dir.py();
    if dag_path.eq(EMPTY_DAG_PATH)? {
        return target_dir(project_dir)?.call_method1("__truediv__", (DEFAULT_DAG_FILE,));
    }
    let path: Bound<'py, PyAny> = imported(py, "pathlib", "Path")?.call1((dag_path,))?;
    if path.call_method0("is_absolute")?.is_truthy()? {
        return Ok(path);
    }
    project_dir.call_method1("__truediv__", (path,))
}

/// Write the DAG JSON artifact when a DAG path is requested.
pub(crate) fn write_dag_artifact<'py>(
    (dag_path, project_dir): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (analysis, recorder): (&Bound<'py, PyAny>, ArtifactRecorder<'_>),
    status: &Status<'py>,
) -> PyResult<()> {
    if dag_path.is_none() {
        return Ok(());
    }
    let py: Python<'py> = analysis.py();
    let started: f64 = monotonic(py)?;
    status.phase(PhaseProgress::started(DAG_PHASE))?;
    let write = || -> PyResult<()> {
        let discovered: Bound<'py, PyAny> = native_field(analysis, "discovered_inputs")?;
        let python_graph: Bound<'py, PyAny> = python_node_graph(&discovered)?;
        let path: Bound<'py, PyAny> = resolved_dag_path(project_dir, dag_path)?;
        let project_name: String = native_field(&discovered, "project_config")?
            .getattr("name")?
            .extract()?;
        let dag_json: String = build_dag_json(
            &native_field(analysis, "graph")?,
            &project_name,
            Some(&python_graph),
        )?;
        let mut batch: ArtifactBatch = ArtifactBatch::new(false, recorder);
        batch.queue(&path, dag_json.into_bytes())?;
        batch.flush(py)
    };
    let written: PyResult<()> = write();
    status.failed_on_error((DAG_PHASE, monotonic(py)? - started), written)?;
    status.phase(PhaseProgress::ended(
        DAG_PHASE,
        monotonic(py)? - started,
        String::new(),
    ))
}

/// Write compiled artifacts to `target/` and return `(written target, write milliseconds)`. `failed_headers` is set when the analysis found errors: each failing model's file starts with its header, and an input error from planning SQL tests becomes one more error diagnostic, with the tests it stopped not written.
pub(crate) fn write_artifacts<'py>(
    (skip_write, failed_headers, project_dir): (
        bool,
        Option<&HashMap<String, String>>,
        &Bound<'py, PyAny>,
    ),
    (analysis, manifest): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (prepared_artifacts, recorder): (&Bound<'py, PyAny>, ArtifactRecorder<'_>),
    status: &Status<'py>,
) -> PyResult<(Bound<'py, PyAny>, i64)> {
    let py: Python<'py> = analysis.py();
    let started: f64 = monotonic(py)?;
    let target: Bound<'py, PyAny> = target_dir(project_dir)?;
    let written: Bound<'py, PyAny> = if skip_write {
        let zero: Bound<'py, PyAny> = 0_i64.into_pyobject(py)?.into_any();
        new_record_with(
            py,
            RecordId::WrittenTarget,
            &[
                ("model_count", zero.clone()),
                ("seed_count", zero.clone()),
                ("function_count", zero.clone()),
                ("audit_count", zero.clone()),
                ("test_count", zero),
                ("target_dir", target),
            ],
        )?
    } else {
        status.phase(PhaseProgress::started(ARTIFACTS_PHASE))?;
        let publish = || -> PyResult<Bound<'py, PyAny>> {
            let staged: Bound<'py, PyAny> = if prepared_artifacts.is_none() {
                py.None().into_bound(py)
            } else {
                call_with(
                    &native_field(prepared_artifacts, "publish")?,
                    &[
                        ("target_dir", target.clone()),
                        ("manifest", manifest.clone()),
                        ("failed_headers", failed_headers.into_bound_py_any(py)?),
                    ],
                )?
            };
            if !staged.is_none() {
                return Ok(staged);
            }
            write_static_target(
                &target,
                (
                    &native_field(analysis, "adapter")?,
                    &native_field(analysis, "graph")?.getattr("project")?,
                ),
                manifest,
                Prepared {
                    input_tree: None,
                    planned_tests: None,
                    recorder,
                    failed_headers,
                },
            )
        };
        let published: PyResult<Bound<'py, PyAny>> = match publish() {
            Err(error) if failed_headers.is_some() => {
                match planning_error_diagnostic(py, &error)? {
                    Some(diagnostic) => withheld_tests(
                        &target,
                        &native_field(analysis, "graph")?.getattr("project")?,
                        diagnostic,
                    ),
                    None => Err(error),
                }
            }
            published => published,
        };
        status.failed_on_error((ARTIFACTS_PHASE, monotonic(py)? - started), published)?
    };
    let write_ms: i64 = elapsed_ms(py, started)?;
    if !skip_write {
        status.phase(PhaseProgress::ended(
            ARTIFACTS_PHASE,
            write_ms as f64 / 1000.0,
            String::new(),
        ))?;
    }
    Ok((written, write_ms))
}

/// The written target of a compile that found errors and wrote no SQL tests, reporting `diagnostic`.
fn withheld_tests<'py>(
    target: &Bound<'py, PyAny>,
    project: &Bound<'py, PyAny>,
    diagnostic: Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = target.py();
    let count = |name: &str| -> PyResult<Bound<'py, PyAny>> {
        Ok(native_field(project, name)?
            .len()?
            .into_pyobject(py)?
            .into_any())
    };
    new_record_with(
        py,
        RecordId::WrittenTarget,
        &[
            ("model_count", count("models")?),
            ("seed_count", count("seeds")?),
            ("function_count", count("functions")?),
            ("audit_count", count("audits")?),
            ("test_count", 0_i64.into_pyobject(py)?.into_any()),
            ("target_dir", target.clone()),
            ("diagnostics", PyTuple::new(py, [diagnostic])?.into_any()),
        ],
    )
}
