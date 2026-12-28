//! Counts, warnings, failures and the skipped rollup of the build footer.

use crate::build_progress::_helpers::error_rows::failure_error_block;
use crate::build_progress::_helpers::text::{pad, skip_detail};
use crate::build_progress::constants::{
    DELTA_SUFFIX, ERROR, FAILED, FINGERPRINTS_UNRECORDED_CODE, NOT_RUN, PASS,
    PYTHON_NODE_NAME_WIDTH, RETENTION_UNRECONCILED_CODE, SKIP_CAUSE_UNRECORDED, SKIPPED,
    SKIPPED_CAUSE_CAP, SKIPPED_EXAMPLE_NAMES, WARN,
};
use crate::build_progress::models::{
    AuditResultText, BuildResultText, ErrorText, FailedItem, PythonNodeText, SkipText, StatusCounts,
};
use crate::cli_text::models::{CliStyle, SummaryCount};
use crate::run_output::main::render_failed_list::render_failed_list;
use crate::run_output::main::short_reason::short_reason;

fn count(label: &str, value: i64) -> SummaryCount {
    SummaryCount {
        label: label.to_owned(),
        value,
    }
}

/// A successful build's completion label when it let `ignored` audit failures through.
pub(crate) fn ignored_label(ignored: i64) -> String {
    let noun: &str = if ignored == 1 { "failure" } else { "failures" };
    format!("Completed successfully \u{00b7} {ignored} audit {noun} ignored")
}

/// `LABEL=value` pairs of one footer line: the `always` labels, and the rest when not zero.
pub(crate) fn summary_counts(counts: &StatusCounts, always: &[&str]) -> Vec<SummaryCount> {
    let shown = |label: &str, value: i64| value > 0 || always.contains(&label);
    [
        ("PASS", counts.pass),
        ("WARN", counts.warn),
        ("FAIL", counts.fail),
        ("TIMEOUT", counts.timeout),
        ("IGNORED", counts.ignored),
        ("INSUFFICIENT", counts.insufficient),
        ("SKIP", counts.skip),
        ("NOT_RUN", counts.not_run),
        ("TOTAL", counts.total()),
    ]
    .into_iter()
    .filter(|(label, value)| shown(label, *value))
    .map(|(label, value)| count(label, value))
    .collect()
}

pub(crate) fn build_audits(result: &BuildResultText) -> impl Iterator<Item = &AuditResultText> {
    result
        .models
        .iter()
        .flat_map(|model| model.audits.iter())
        .chain(result.source_audits.iter())
        .chain(result.end_audits.iter())
}

/// Whether an audit counts as a failure: an error the build did not let through.
fn audit_failed(audit: &AuditResultText) -> bool {
    audit.outcome == ERROR && !audit.ignored
}

/// One titled footer section that is shown only when it has entries.
struct Section {
    title: String,
    lines: Vec<String>,
}

impl Section {
    fn new(title: String) -> Self {
        Self {
            title,
            lines: Vec::new(),
        }
    }

    fn entry(&mut self, heading: String, body: impl IntoIterator<Item = String>) {
        self.lines.push(heading);
        self.lines.extend(body);
        self.lines.push(String::new());
    }

    fn failure(&mut self, heading: String, error: &ErrorText, style: CliStyle) {
        self.failure_with(heading, error, None, style);
    }

    fn failure_with(
        &mut self,
        heading: String,
        error: &ErrorText,
        extra: Option<String>,
        style: CliStyle,
    ) {
        let mut body: Vec<String> = Vec::new();
        if let Some(message) = &error.message {
            body.extend(failure_error_block(
                (error.code.as_deref(), message, error.help.as_deref()),
                style,
            ));
        }
        body.extend(extra);
        self.entry(heading, body);
    }

    fn finish(self) -> Vec<String> {
        if self.lines.is_empty() {
            return Vec::new();
        }
        let mut lines: Vec<String> = vec![String::new(), self.title, String::new()];
        lines.extend(self.lines);
        lines
    }
}

fn audit_warning(audit: &AuditResultText) -> String {
    let name: String = match audit.attached_column_name.as_deref() {
        Some(column) if !column.is_empty() => format!("{} ({column})", audit.audit_name),
        _ => audit.audit_name.clone(),
    };
    if audit.measurement {
        return format!("    audit {name} measured {}", audit.measured_value);
    }
    let row_label: &str = if audit.row_count == 1 { "row" } else { "rows" };
    format!("    audit {name} returned {} {row_label}", audit.row_count)
}

pub(crate) fn warning_details(
    result: &BuildResultText,
    python: &[PythonNodeText],
    style: CliStyle,
) -> Vec<String> {
    let mut section: Section = Section::new(style.warning_strong("Warnings:"));
    if let Some(warning) = &result.unrecorded_fingerprints {
        section.entry(
            "  fingerprints".to_owned(),
            [format!("    {FINGERPRINTS_UNRECORDED_CODE} {warning}")],
        );
    }
    if let Some(warning) = &result.unreconciled_retention {
        section.entry(
            "  retention".to_owned(),
            [format!("    {RETENTION_UNRECONCILED_CODE} {warning}")],
        );
    }
    for model in &result.models {
        let mut warnings: Vec<String> = model
            .audits
            .iter()
            .filter(|audit| audit.outcome == WARN)
            .map(audit_warning)
            .collect();
        warnings.extend(
            model
                .warnings
                .iter()
                .map(|warning| format!("    {warning}")),
        );
        if !warnings.is_empty() {
            section.entry(format!("  {}", model.name), warnings);
        }
    }
    let labelled = result
        .functions
        .iter()
        .map(|function| {
            (
                format!("{}  ({})", function.name, function.kind),
                &function.warnings,
            )
        })
        .chain(result.loads.iter().map(|load| {
            let kind: String = match load.loader_name.is_empty() {
                true => load.resource_kind.clone(),
                false => format!("loader {}", load.loader_name),
            };
            (format!("{}  ({kind})", load.source_name), &load.warnings)
        }))
        .chain(
            python
                .iter()
                .map(|node| (format!("{}  ({})", node.name, node.kind), &node.warnings)),
        );
    for (label, messages) in labelled {
        if !messages.is_empty() {
            section.entry(
                format!("  {label}"),
                messages.iter().map(|message| format!("    {message}")),
            );
        }
    }
    section.finish()
}

fn inspection_relation_message(relation: &str) -> String {
    if relation.ends_with(DELTA_SUFFIX) {
        return format!("delta table kept for inspection: {relation}");
    }
    format!("staging table kept for inspection: {relation}")
}

fn message_error(message: Option<&String>) -> ErrorText {
    ErrorText {
        message: message.cloned(),
        ..ErrorText::default()
    }
}

/// Each ignored audit failure under the model, source or check it audits, marked ignored.
pub(crate) fn ignored_failure_details(result: &BuildResultText, style: CliStyle) -> Vec<String> {
    let mut section: Section = Section::new(style.warning_strong("Ignored audit failures:"));
    for model in &result.models {
        let ignored: Vec<String> = model
            .audits
            .iter()
            .filter(|audit| audit.ignored)
            .map(ignored_audit)
            .collect();
        if !ignored.is_empty() {
            section.entry(format!("  {}", model.name), ignored);
        }
    }
    for audit in result
        .source_audits
        .iter()
        .chain(result.end_audits.iter())
        .filter(|audit| audit.ignored)
    {
        let target: &str = audit
            .attached_target_name
            .as_deref()
            .unwrap_or(&audit.audit_name);
        section.entry(format!("  {target}"), [ignored_audit(audit)]);
    }
    section.finish()
}

/// An ignored audit failure: what it found, or the error that failed it, then that it was ignored.
fn ignored_audit(audit: &AuditResultText) -> String {
    match &audit.execution_error {
        Some(error) => format!("    audit {} failed: {error} (ignored)", audit.audit_name),
        None => format!("{} (ignored)", audit_warning(audit)),
    }
}

pub(crate) fn failure_details(result: &BuildResultText, style: CliStyle) -> Vec<String> {
    let mut section: Section = Section::new(style.error_strong("Failures:"));
    for load in result.loads.iter().filter(|load| load.status == FAILED) {
        section.failure(
            format!("  {}  ({})", load.source_name, load.resource_kind),
            &message_error(load.error_message.as_ref()),
            style,
        );
    }
    for seed in result.seeds.iter().filter(|seed| seed.status == FAILED) {
        section.failure(format!("  {}  (seed)", seed.name), &seed.error, style);
    }
    for model in result.models.iter().filter(|model| model.status == FAILED) {
        let phase: String = match model.failed_phase.as_deref() {
            Some(phase) if !phase.is_empty() => format!("  ({phase})"),
            _ => String::new(),
        };
        section.failure_with(
            format!("  {}{phase}", model.name),
            &model.error,
            model
                .staging_relation
                .as_deref()
                .map(|relation| format!("    {}", inspection_relation_message(relation))),
            style,
        );
    }
    for function in result
        .functions
        .iter()
        .filter(|function| function.status == FAILED)
    {
        section.failure(
            format!("  {}  ({})", function.name, function.kind),
            &function.error,
            style,
        );
    }
    for test in result.tests.iter().filter(|test| test.outcome != PASS) {
        section.failure(format!("  {}  (test)", test.label), &test.error, style);
    }
    for audit in result.source_audits.iter().chain(result.end_audits.iter()) {
        if audit.execution_error.is_none() {
            continue;
        }
        let target: String = audit
            .attached_target_name
            .as_deref()
            .map_or_else(String::new, |target| format!(" on {target}"));
        section.failure(
            format!("  {}{target}  (audit)", audit.audit_name),
            &message_error(audit.execution_error.as_ref()),
            style,
        );
    }
    section.finish()
}

pub(crate) fn python_failure_details(python: &[PythonNodeText], style: CliStyle) -> Vec<String> {
    let failed: Vec<&PythonNodeText> = python.iter().filter(|node| node.status == FAILED).collect();
    if failed.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<String> = vec![
        String::new(),
        style.error_strong("Python node failures:"),
        String::new(),
    ];
    for node in failed {
        let message: &str = match node.error_message.as_deref() {
            Some(message) if !message.is_empty() => message,
            _ => "Python node failed",
        };
        lines.push(format!(
            "  {}{} {}",
            pad(&node.kind, 10),
            pad(&node.name, PYTHON_NODE_NAME_WIDTH),
            style.error(message)
        ));
    }
    lines
}

/// `Not run (N):` with each end-of-build audit whose reads the target doesn't have, and what it reads.
pub(crate) fn not_run_details(result: &BuildResultText, style: CliStyle) -> Vec<String> {
    let not_run: Vec<&AuditResultText> = build_audits(result)
        .filter(|audit| audit.outcome == NOT_RUN)
        .collect();
    if not_run.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<String> = vec![
        String::new(),
        style.warning_strong(&format!("Not run ({}):", not_run.len())),
    ];
    for audit in not_run {
        lines.push(format!(
            "  {}  (audit) {}",
            audit.audit_name,
            audit.skip_reason.as_deref().unwrap_or_default()
        ));
    }
    lines
}

/// The cause a skipped row is grouped under: its reason, or its skip mode when it has none.
fn skip_cause(skip: &SkipText) -> String {
    if let Some(reason) = skip.reason.as_deref().map(str::trim)
        && !reason.is_empty()
    {
        return reason.to_owned();
    }
    match skip_detail(skip).trim_start() {
        "skip" => SKIP_CAUSE_UNRECORDED.to_owned(),
        cause => cause.to_owned(),
    }
}

fn reason_cause(reason: Option<&String>) -> String {
    skip_cause(&SkipText {
        mode: None,
        reason: reason.cloned(),
    })
}

/// Every skipped node and end-of-build audit with the cause it is grouped under.
fn skipped_items(result: &BuildResultText, python: &[PythonNodeText]) -> Vec<(String, String)> {
    let mut items: Vec<(String, String)> = Vec::new();
    for model in result.models.iter().filter(|model| model.status == SKIPPED) {
        items.push((skip_cause(&model.skip), model.name.clone()));
    }
    for node in result
        .seeds
        .iter()
        .chain(&result.functions)
        .filter(|node| node.status == SKIPPED)
    {
        items.push((reason_cause(node.skip_reason.as_ref()), node.name.clone()));
    }
    for load in result.loads.iter().filter(|load| load.status == SKIPPED) {
        items.push((skip_cause(&load.skip), load.source_name.clone()));
    }
    for node in python.iter().filter(|node| node.status == SKIPPED) {
        items.push((reason_cause(node.skip_reason.as_ref()), node.name.clone()));
    }
    for audit in result
        .end_audits
        .iter()
        .filter(|audit| audit.outcome == SKIPPED)
    {
        items.push((
            reason_cause(audit.skip_reason.as_ref()),
            format!("audit {}", audit.audit_name),
        ));
    }
    items
}

/// `Skipped (N):` with one line per cause, largest first, naming a few of what it skipped.
pub(crate) fn skipped_rollup(
    result: &BuildResultText,
    python: &[PythonNodeText],
    style: CliStyle,
) -> Vec<String> {
    let items: Vec<(String, String)> = skipped_items(result, python);
    if items.is_empty() {
        return Vec::new();
    }
    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
    for (cause, name) in &items {
        match groups.iter_mut().find(|(existing, _)| *existing == cause) {
            Some((_, names)) => names.push(name),
            None => groups.push((cause, vec![name])),
        }
    }
    groups.sort_by_key(|(_, names)| std::cmp::Reverse(names.len()));
    let mut lines: Vec<String> = vec![
        String::new(),
        style.muted(&format!("Skipped ({}):", items.len())),
    ];
    let count_width: usize = groups
        .first()
        .map_or(1, |(_, names)| names.len().to_string().len());
    for (cause, names) in groups.iter().take(SKIPPED_CAUSE_CAP) {
        let mut shown: Vec<String> = names
            .iter()
            .take(SKIPPED_EXAMPLE_NAMES)
            .map(|name| (*name).to_owned())
            .collect();
        if names.len() > SKIPPED_EXAMPLE_NAMES {
            shown.push(format!("+{} more", names.len() - SKIPPED_EXAMPLE_NAMES));
        }
        lines.push(style.muted(&format!(
            "  {:>count_width$}  {cause}: {}",
            names.len(),
            shown.join(", ")
        )));
    }
    if groups.len() > SKIPPED_CAUSE_CAP {
        let hidden: usize = groups
            .iter()
            .skip(SKIPPED_CAUSE_CAP)
            .map(|(_, names)| names.len())
            .sum();
        let other: usize = groups.len() - SKIPPED_CAUSE_CAP;
        let label: &str = if other == 1 { "cause" } else { "causes" };
        lines.push(style.muted(&format!(
            "  {hidden} more under {other} other {label}; --json lists every one"
        )));
    }
    lines
}

/// `audit name (column) on target`, the name a failed audit is listed under.
fn audit_label(audit: &AuditResultText) -> String {
    let name: String = match audit.attached_column_name.as_deref() {
        Some(column) if !column.is_empty() => format!("audit {} ({column})", audit.audit_name),
        _ => format!("audit {}", audit.audit_name),
    };
    match audit.attached_target_name.as_deref() {
        Some(target) => format!("{name} on {target}"),
        None => name,
    }
}

/// Each counted failure for `Failed (N):`, in its order: failed nodes, then failed tests and audits. An audit that found rows says what it found, its message also naming the audit.
pub(crate) fn failed_items(result: &BuildResultText, python: &[PythonNodeText]) -> Vec<FailedItem> {
    let coded = |name: &str, error: &ErrorText| FailedItem {
        name: name.to_owned(),
        code: error.code.clone(),
        message: error.message.clone(),
        reason: error
            .message
            .as_deref()
            .map_or_else(String::new, |message| {
                short_reason(error.code.as_deref(), message)
            }),
    };
    let uncoded = |name: &str, message: Option<&String>| FailedItem {
        name: name.to_owned(),
        code: None,
        message: message.cloned(),
        reason: message.map_or_else(String::new, |text| short_reason(None, text)),
    };
    let mut items: Vec<FailedItem> = Vec::new();
    for load in result.loads.iter().filter(|load| load.status == FAILED) {
        items.push(uncoded(&load.source_name, load.error_message.as_ref()));
    }
    for seed in result.seeds.iter().filter(|seed| seed.status == FAILED) {
        items.push(coded(&seed.name, &seed.error));
    }
    for model in result.models.iter().filter(|model| model.status == FAILED) {
        items.push(coded(&model.name, &model.error));
    }
    for function in result
        .functions
        .iter()
        .filter(|function| function.status == FAILED)
    {
        items.push(coded(&function.name, &function.error));
    }
    for node in python.iter().filter(|node| node.status == FAILED) {
        items.push(uncoded(&node.name, node.error_message.as_ref()));
    }
    for test in result.tests.iter().filter(|test| test.outcome != PASS) {
        items.push(coded(&test.label, &test.error));
    }
    for audit in build_audits(result).filter(|audit| audit_failed(audit)) {
        let found: String = match &audit.execution_error {
            Some(error) => short_reason(None, error),
            None if audit.measurement => format!("measured {}", audit.measured_value),
            None => format!(
                "{} {}",
                audit.row_count,
                if audit.row_count == 1 { "row" } else { "rows" }
            ),
        };
        let name: String = audit_label(audit);
        items.push(FailedItem {
            message: Some(
                audit
                    .execution_error
                    .clone()
                    .unwrap_or_else(|| format!("{name}: {found}")),
            ),
            name,
            code: None,
            reason: found,
        });
    }
    items
}

/// The sections before the completion line: warnings, failures, not run, skipped, then the failed list.
pub(crate) fn footer_sections(
    result: &BuildResultText,
    python: &[PythonNodeText],
    style: CliStyle,
) -> Vec<String> {
    let mut lines: Vec<String> = warning_details(result, python, style);
    lines.extend(ignored_failure_details(result, style));
    lines.extend(failure_details(result, style));
    lines.extend(python_failure_details(python, style));
    lines.extend(not_run_details(result, style));
    lines.extend(skipped_rollup(result, python, style));
    let failed: Vec<(String, String)> = failed_items(result, python)
        .into_iter()
        .map(|item| (item.name, item.reason))
        .collect();
    lines.extend(
        render_failed_list(&failed, false, style)
            .lines()
            .map(str::to_owned),
    );
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}
