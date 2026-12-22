//! The persistent row of a finished seed, function or source load, with a seed's audits under it.

use crate::build_progress::_helpers::audits::aggregate_audit_results;
use crate::build_progress::_helpers::error_rows::error_detail;
use crate::build_progress::_helpers::model_rows::{SubRows, audit_row};
use crate::build_progress::_helpers::rows::{
    TopLevelRow, event_blocks, prefix_width, top_level_line,
};
use crate::build_progress::_helpers::text::{
    counter_text, execution_status_display, format_duration, skip_detail, truncate_name,
};
use crate::build_progress::constants::{FAILED, SINK_KIND, SKIPPED, SUB_INDENT};
use crate::build_progress::models::{ErrorText, ProgressLayout, ResourceResult, SkipText};
use crate::cli_text::models::CliStyle;
use crate::number_text::main::format_thousands::format_thousands;

/// The row at `counter`, its log and SQL blocks, and its inline error.
#[must_use]
pub fn render_resource_result(
    result: ResourceResult<'_>,
    counter: usize,
    layout: ProgressLayout,
    style: CliStyle,
) -> String {
    let counter: String = counter_text(counter, layout.total);
    match result {
        ResourceResult::Node(node) => {
            let detail: String = if node.status == SKIPPED {
                skip_detail(&SkipText {
                    mode: None,
                    reason: node.skip_reason.clone(),
                })
            } else {
                String::new()
            };
            let mut text: String = top_level_line(
                &TopLevelRow {
                    counter: &counter,
                    resource_type: &node.kind,
                    name: &truncate_name(&node.name, layout.name_width),
                    status: &execution_status_display(&node.status),
                    duration: &format_duration(node.duration_ms),
                    detail: &detail,
                },
                layout,
                style,
            );
            let sub: SubRows = SubRows {
                pad: " ".repeat(prefix_width(layout) + SUB_INDENT),
                name_width: layout.name_width.saturating_sub(SUB_INDENT),
                style,
            };
            for entry in aggregate_audit_results(&node.audits) {
                text.push_str(&audit_row(&entry, &sub));
            }
            if node.status == FAILED
                && let Some(message) = node.error.message.as_deref().filter(|m| !m.is_empty())
            {
                text.push_str(&error_detail(
                    (&node.error, message),
                    (prefix_width(layout), layout.columns),
                    false,
                    style,
                ));
            }
            text
        }
        ResourceResult::Load(load) => {
            let detail: String = match load.rows_affected {
                _ if load.status == SKIPPED => skip_detail(&load.skip),
                Some(rows) => {
                    let to: String = load
                        .destination
                        .as_ref()
                        .map_or_else(String::new, |destination| format!("  to {destination}"));
                    let route: String = load
                        .route
                        .as_ref()
                        .map_or_else(String::new, |route| format!("  {route}"));
                    format!("  rows={}{to}{route}", format_thousands(i128::from(rows)))
                }
                None => String::new(),
            };
            let mut text: String = top_level_line(
                &TopLevelRow {
                    counter: &counter,
                    resource_type: &load.resource_kind,
                    name: &truncate_name(&load.source_name, layout.name_width),
                    status: &execution_status_display(&load.status),
                    duration: &format_duration(load.duration_ms),
                    detail: &detail,
                },
                layout,
                style,
            );
            text.push_str(&event_blocks(&load.events, layout.verbose, style));
            if load.status == FAILED
                && let Some(message) = load.error_message.as_deref().filter(|m| !m.is_empty())
            {
                text.push_str(&error_detail(
                    (
                        &ErrorText {
                            code: load
                                .error_code
                                .clone()
                                .filter(|_| load.resource_kind == SINK_KIND),
                            ..ErrorText::default()
                        },
                        message,
                    ),
                    (prefix_width(layout), layout.columns),
                    false,
                    style,
                ));
            }
            text
        }
    }
}
