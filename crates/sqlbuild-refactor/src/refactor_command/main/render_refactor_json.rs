//! The JSON output of `sqb rename` and `sqb mv`.

use dagnet_core::json::errors::JsonEmitError;
use dagnet_core::json::main::dumps::dumps;
use dagnet_core::json::models::{JsonDialect, JsonValue, StdlibJsonOptions};

use crate::refactor_command::_helpers::json::{
    batch_moves, count, diagnostic_array, file, location, object, operation_value, optional_text,
    text,
};
use crate::refactor_command::_helpers::output_text::refactor_target;
use crate::refactor_command::models::{BaselineComparison, RefactorDiagnostic, RefactorStatus};
use crate::refactoring::models::{RefactorOperation, RefactorPlan};

/// The same facts as the text output, as stable JSON with a trailing newline.
pub fn render_refactor_json(
    plan: &RefactorPlan,
    (status, diagnostics, baseline): (RefactorStatus, &[RefactorDiagnostic], &BaselineComparison),
) -> Result<String, JsonEmitError> {
    let request = &plan.request;
    let changed: usize = if status == RefactorStatus::Applied {
        plan.changes.len()
    } else {
        0
    };
    let mut entries: Vec<(&str, JsonValue)> = vec![
        ("operation", text(operation_value(plan))),
        ("target", text(&json_target(plan))),
        ("new_name", text(&request.new_name)),
        ("destination", optional_text(request.destination.as_deref())),
        ("cascade", JsonValue::Bool(request.cascade)),
        ("status", text(status.value())),
        ("files_changed", count(changed)),
        (
            "files",
            JsonValue::Array(plan.changes.iter().map(file).collect()),
        ),
        (
            "migrations",
            JsonValue::Array(
                plan.migrations
                    .iter()
                    .map(|migration| {
                        object(vec![
                            ("model", text(&migration.model_name)),
                            ("declaration", text(&migration.declaration)),
                            ("reason", text(&migration.reason)),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "renamed_columns",
            JsonValue::Array(
                plan.renamed_columns
                    .iter()
                    .map(|(model, old, new)| {
                        object(vec![
                            ("model", text(model)),
                            ("from", text(old)),
                            ("to", text(new)),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "manual",
            JsonValue::Array(plan.manual.iter().map(location).collect()),
        ),
        (
            "blocking",
            JsonValue::Array(plan.blocking.iter().map(location).collect()),
        ),
        (
            "notes",
            JsonValue::Array(plan.notes.iter().map(location).collect()),
        ),
        (
            "compile",
            object(vec![
                ("ok", JsonValue::Bool(diagnostics.is_empty())),
                ("errors", diagnostic_array(diagnostics)),
            ]),
        ),
        (
            "rule_baseline",
            object(vec![
                ("before", diagnostic_array(&baseline.before)),
                ("remaining", diagnostic_array(&baseline.remaining)),
                ("resolved", diagnostic_array(&baseline.resolved)),
            ]),
        ),
    ];
    if !plan.batch.is_empty() {
        let key: &str = if request.operation == RefactorOperation::MoveModel {
            "moves"
        } else {
            "renames"
        };
        entries.insert(4, (key, batch_moves(plan)));
    }
    let payload: JsonValue = object(entries);
    let dialect: JsonDialect = JsonDialect::Stdlib(StdlibJsonOptions::new(Some(2)));
    Ok(format!("{}\n", dumps(&payload, &dialect)?))
}

/// The target of the one refactoring, or of the first move of a batch.
fn json_target(plan: &RefactorPlan) -> String {
    if plan.batch.is_empty() {
        refactor_target(plan)
    } else {
        format!("model:{}", plan.request.model_name)
    }
}
