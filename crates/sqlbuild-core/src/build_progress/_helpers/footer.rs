//! Counts, warnings, failures and the skipped rollup of the build footer.

use crate::build_progress::_helpers::error_rows::failure_error_block;
use crate::build_progress::_helpers::text::pad;
use crate::build_progress::constants::{
    DELTA_SUFFIX, ERROR, FAILED, INSUFFICIENT, NOT_RUN, PASS, PYTHON_NODE_NAME_WIDTH, SKIPPED,
    SKIPPED_ROLLUP_CAP, SUCCESS, TIMEOUT_CODE, TIMEOUT_OUTCOME, WARN,
};
use crate::build_progress::models::{AuditResultText, BuildResultText, ErrorText, PythonNodeText};
use crate::cli_text::models::{CliStyle, SummaryCount};
use crate::run_output::main::render_failed_list::render_failed_list;
use crate::run_output::main::short_reason::short_reason;

/// Pass, warn, fail, timeout and skip counts of one footer line.
#[derive(Default)]
pub(crate) struct FooterCounts {
    pub(crate) pass: i64,
    pub(crate) warn: i64,
    pub(crate) fail: i64,
    pub(crate) timeout: i64,
    pub(crate) skip: i64,
    /// Error-severity audit failures the build let through; not counted as failures.
    pub(crate) ignored: i64,
    /// Audits without enough data to decide.
    pub(crate) insufficient: i64,
    /// End-of-build audits whose reads the target doesn't have; neither passes nor failures.
    pub(crate) not_run: i64,
}

impl FooterCounts {
    fn status(&mut self, status: &str, warned: bool) {
        match status {
            SUCCESS if warned => self.warn += 1,
            SUCCESS => self.pass += 1,
            FAILED => self.fail += 1,
            SKIPPED => self.skip += 1,
            _ => {}
        }
    }

    pub(crate) fn total(&self) -> i64 {
        self.pass
            + self.warn
            + self.fail
            + self.timeout
            + self.skip
            + self.ignored
            + self.insufficient
            + self.not_run
    }
}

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
pub(crate) fn summary_counts(counts: &FooterCounts, always: &[&str]) -> Vec<SummaryCount> {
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

/// The two footer lines' counts: nodes, which the progress rows number, and the audits and tests run on them.
pub(crate) struct ResultCounts {
    pub(crate) nodes: FooterCounts,
    pub(crate) checks: FooterCounts,
}

fn build_audits(result: &BuildResultText) -> impl Iterator<Item = &AuditResultText> {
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

pub(crate) fn count_results(result: &BuildResultText, python: &[PythonNodeText]) -> ResultCounts {
    let mut nodes: FooterCounts = FooterCounts::default();
    for model in &result.models {
        if model.status == FAILED && model.error.code.as_deref() == Some(TIMEOUT_CODE) {
            nodes.timeout += 1;
        } else {
            nodes.status(&model.status, !model.warnings.is_empty());
        }
    }
    for seed in &result.seeds {
        nodes.status(&seed.status, false);
    }
    for function in &result.functions {
        nodes.status(&function.status, !function.warnings.is_empty());
    }
    for load in &result.loads {
        nodes.status(&load.status, !load.warnings.is_empty());
    }
    for node in python {
        nodes.status(&node.status, !node.warnings.is_empty());
    }
    let mut checks: FooterCounts = FooterCounts::default();
    for audit in build_audits(result) {
        match audit.outcome.as_str() {
            PASS => checks.pass += 1,
            WARN => checks.warn += 1,
            ERROR if audit.ignored => checks.ignored += 1,
            ERROR => checks.fail += 1,
            INSUFFICIENT => checks.insufficient += 1,
            SKIPPED => checks.skip += 1,
            NOT_RUN => checks.not_run += 1,
            _ => {}
        }
    }
    for test in &result.tests {
        match test.outcome.as_str() {
            PASS => checks.pass += 1,
            TIMEOUT_OUTCOME => checks.timeout += 1,
            _ => checks.fail += 1,
        }
    }
    ResultCounts { nodes, checks }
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
            (
                format!("{}  (loader {})", load.source_name, load.loader_name),
                &load.warnings,
            )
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

/// A skipped audit's rollup entry: its name and why it did not run.
fn skipped_audit_label(audit: &AuditResultText) -> String {
    match &audit.skip_reason {
        Some(reason) => format!("{} (audit, {reason})", audit.audit_name),
        None => format!("{} (audit)", audit.audit_name),
    }
}

pub(crate) fn skipped_rollup(
    result: &BuildResultText,
    python: &[PythonNodeText],
    style: CliStyle,
) -> Vec<String> {
    let names: Vec<&str> = result
        .models
        .iter()
        .filter(|model| model.status == SKIPPED)
        .map(|model| model.name.as_str())
        .chain(
            result
                .seeds
                .iter()
                .filter(|seed| seed.status == SKIPPED)
                .map(|seed| seed.name.as_str()),
        )
        .chain(
            result
                .functions
                .iter()
                .filter(|function| function.status == SKIPPED)
                .map(|function| function.name.as_str()),
        )
        .chain(
            result
                .loads
                .iter()
                .filter(|load| load.status == SKIPPED)
                .map(|load| load.source_name.as_str()),
        )
        .chain(
            python
                .iter()
                .filter(|node| node.status == SKIPPED)
                .map(|node| node.name.as_str()),
        )
        .collect();
    let names: Vec<String> = names
        .into_iter()
        .map(str::to_owned)
        .chain(
            result
                .end_audits
                .iter()
                .filter(|audit| audit.outcome == SKIPPED)
                .map(skipped_audit_label),
        )
        .collect();
    if names.is_empty() {
        return Vec::new();
    }
    let visible: Vec<&str> = names
        .iter()
        .take(SKIPPED_ROLLUP_CAP)
        .map(String::as_str)
        .collect();
    let remaining: usize = names.len() - visible.len();
    let mut rendered: String = visible.join(", ");
    if remaining > 0 {
        rendered = format!("{rendered}, ... (+{remaining} more)");
    }
    vec![
        String::new(),
        style.muted(&format!("Skipped ({}): {rendered}", names.len())),
    ]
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

/// One `(name, short reason)` per counted failure for `Failed (N):`: failed nodes, then failed tests and audits.
pub(crate) fn failed_items(
    result: &BuildResultText,
    python: &[PythonNodeText],
) -> Vec<(String, String)> {
    let reason = |error: &ErrorText| {
        error
            .message
            .as_deref()
            .map_or_else(String::new, |message| {
                short_reason(error.code.as_deref(), message)
            })
    };
    let message_reason = |message: Option<&String>| {
        message.map_or_else(String::new, |text| short_reason(None, text))
    };
    let mut items: Vec<(String, String)> = Vec::new();
    for load in result.loads.iter().filter(|load| load.status == FAILED) {
        items.push((
            load.source_name.clone(),
            message_reason(load.error_message.as_ref()),
        ));
    }
    for seed in result.seeds.iter().filter(|seed| seed.status == FAILED) {
        items.push((seed.name.clone(), reason(&seed.error)));
    }
    for model in result.models.iter().filter(|model| model.status == FAILED) {
        items.push((model.name.clone(), reason(&model.error)));
    }
    for function in result
        .functions
        .iter()
        .filter(|function| function.status == FAILED)
    {
        items.push((function.name.clone(), reason(&function.error)));
    }
    for node in python.iter().filter(|node| node.status == FAILED) {
        items.push((
            node.name.clone(),
            message_reason(node.error_message.as_ref()),
        ));
    }
    for test in result.tests.iter().filter(|test| test.outcome != PASS) {
        items.push((test.label.clone(), reason(&test.error)));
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
        items.push((audit_label(audit), found));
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
    let failed: Vec<(String, String)> = failed_items(result, python);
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
