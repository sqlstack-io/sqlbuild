//! Sources, functions and audits are read from their retained native records.

use crate::project_snapshot::_helpers::snapshot::relative_path::relative_path;
use std::collections::BTreeMap;

use pyo3::prelude::{PyAnyMethods, PyResult, Python};
use serde_json::{Value, json};
use sqlbuild_core::nested_progress::main::audit_resource_id::audit_resource_id;
use sqlbuild_orchestration::snapshots::models::SnapshotNode;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::compiled_project::main::plain_value::plain_value;
use crate::compiled_project::models::NativeCompiledProject;
use crate::compiled_views::models::NativeProjectView;
use crate::project_snapshot::_helpers::snapshot::snapshot_boundary::boundary_nodes;
use crate::project_snapshot::_helpers::snapshot::snapshot_boundary::columns;
use crate::project_snapshot::_helpers::snapshot::snapshot_boundary::metadata;
use crate::project_snapshot::_helpers::snapshot::snapshot_loads::load_nodes;
use crate::project_snapshot::_helpers::snapshot::snapshot_project::dependency_keys;
use crate::project_snapshot::_helpers::snapshot::snapshot_project::destination;
use crate::project_snapshot::_helpers::snapshot::snapshot_project::insert_node;
use crate::project_snapshot::_helpers::snapshot::snapshot_sinks::sink_nodes;
use crate::resource_views::models::NativeCompiledFunction;

pub(crate) fn resource_nodes(
    py: Python<'_>,
    project: &NativeProjectView,
    owner: &NativeCompiledProject,
    mut nodes: BTreeMap<String, SnapshotNode>,
) -> PyResult<BTreeMap<String, SnapshotNode>> {
    nodes = load_nodes(py, project, nodes)?;
    nodes = sink_nodes(py, project, nodes)?;
    for source in owner.sources() {
        let attached = &source.attached;
        let entry = attached.host.entry.bind(py);
        let load: Option<String> = native_field(entry, "load")?.extract()?;
        let loader: Option<String> = native_field(entry, "loader")?.extract()?;
        let mut definition: Value = json!({
            "name": attached.name,
            "path": relative_path(attached.host.source_file.bind(py))?,
            "database": attached.database,
            "schema": attached.schema,
            "table": attached.table,
            "expression": attached.expression,
            "contract": attached.contract,
            "description": attached.description,
            "namespace": source.namespace,
            "columns": columns(attached.host.columns.bind(py).as_any())?,
            "meta": plain_value(attached.host.meta.bind(py))?,
            "entry": metadata(attached.host.entry.bind(py), &[
                "loader", "load", "write_strategy", "cursor_column", "unique_key",
                "final", "load_batch_size", "freshness",
            ])?,
        });
        let filled_by: Option<String> = load
            .map(|load| format!("load:{load}"))
            .or_else(|| loader.map(|loader| format!("loader:{loader}")));
        if let (Some(filled_by), Some(fields)) = (filled_by, definition.as_object_mut()) {
            fields.insert("deps".to_owned(), json!([filled_by]));
        }
        nodes = insert_node(
            nodes,
            format!("source:{}", attached.name),
            SnapshotNode {
                kind: "source".into(),
                definition,
                raw_sql: None,
                compiled_sql: attached.expression.clone(),
                python_source: None,
            },
        )?;
    }
    let function_views = project.functions(py);
    for (function, view) in owner
        .functions()
        .iter()
        .zip(function_views.bind(py).try_iter()?)
    {
        let effective = view?
            .cast::<NativeCompiledFunction>()?
            .get()
            .current_destinations(py)?
            .0;
        let attached = &function.attached;
        let kind = attached.node_type();
        let python = attached.python.as_ref().map(|runtime| {
            json!({
                "version": runtime.runtime_version,
                "entry_point": runtime.entry_point,
                "packages": runtime.packages,
            })
        });
        nodes = insert_node(
            nodes,
            format!("{kind}:{}", attached.name),
            SnapshotNode {
                kind: kind.into(),
                definition: json!({
                    "name": attached.name,
                    "path": attached.relative_path,
                    "arguments": attached.arguments,
                    "returns": attached.returns,
                    "return_columns": attached.return_columns,
                    "destination": destination(&effective),
                    "python": python,
                    "tags": attached.tags,
                    "description": attached.description,
                    "deps": dependency_keys(function.deps.as_deref().unwrap_or_default()),
                }),
                raw_sql: None,
                compiled_sql: attached.python.is_none().then(|| attached.body.clone()),
                python_source: attached.python.is_some().then(|| attached.body.clone()),
            },
        )?;
    }
    for audit in owner.audits() {
        let attached = &audit.attached;
        let target: Option<Value> = attached.target.as_ref().map(
            |target| json!({"kind": target.kind, "name": target.name, "column": target.column}),
        );
        let key = match &attached.target {
            Some(target) => audit_resource_id(
                attached.compiled_name(),
                &target.kind,
                (Some(&target.name), target.column.as_deref()),
            ),
            None => format!("audit:{}", attached.compiled_name()),
        };
        nodes = insert_node(
            nodes,
            key,
            SnapshotNode {
                kind: "audit".into(),
                definition: json!({
                    "name": attached.compiled_name(),
                    "definition_name": attached.definition_name,
                    "measurement": attached.measurement,
                    "evidence_sql": attached.evidence_sql,
                    "target": target,
                    "severity": attached.severity,
                    "run_scope": attached.run_scope,
                    "always_run": attached.always_run,
                    "description": attached.description,
                    "policy": metadata(attached.host.audit_block.bind(py), &[
                        "evaluation_mode", "measurement_contract",
                    ])?,
                    "thresholds": plain_value(
                        attached.host.thresholds.bind(py),
                    )?,
                    "minimum_samples": plain_value(
                        attached.host.minimum_samples.bind(py),
                    )?,
                    "evidence_limit": plain_value(
                        attached.host.evidence_limit.bind(py),
                    )?,
                    "deps": dependency_keys(audit.scope_deps.as_deref().unwrap_or_default()),
                }),
                raw_sql: None,
                compiled_sql: Some(attached.sql_body.clone()),
                python_source: None,
            },
        )?;
    }
    boundary_nodes(py, project, owner, nodes)
}
