//! The refusals of a local run in about one screen: one row per cause, grouped by who can act on it.

use std::collections::HashSet;

use crate::cli_text::models::CliStyle;
use crate::run_on::_helpers::groups::group_refusals;
use crate::run_on::_helpers::kinds::{REFUSAL_KINDS, RefusalKind, refusal_kind, split_line};
use crate::run_on::_helpers::text::{
    BlockStyle, SeenTexts, group_counts, group_lines, group_message, keep_code_whole, origin_name,
    plural, unwrap_code,
};
use crate::run_on::constants::{
    ALLOW_TITLE, CANNOT_RUN_LOCALLY_TITLE, DEFECT_TITLE, FIX_TITLE, GAP_TITLE, INTERNAL_TITLE,
    REPORT_FALLBACK_COLUMNS, SUMMARY_CONSTRUCTS, SUMMARY_ROWS,
};
use crate::run_on::models::{RefusalGroup, RunOnDecision};
use crate::run_output::constants::UNWRAPPED_COLUMNS;
use dagnet_core::text::main::text_wrap::text_wrap;

/// A row's counts sit at the right edge only with at least this many spaces before them.
const MIN_COUNT_GAP: usize = 2;
const MIN_WIDTH: usize = 30;

fn kind_title(kind: RefusalKind) -> &'static str {
    match kind {
        RefusalKind::Fix => FIX_TITLE,
        RefusalKind::Allow => ALLOW_TITLE,
        RefusalKind::Gap => GAP_TITLE,
        RefusalKind::Internal => INTERNAL_TITLE,
        RefusalKind::Defect => DEFECT_TITLE,
    }
}

/// How many distinct items `groups` block.
fn item_count(groups: &[&RefusalGroup]) -> usize {
    groups
        .iter()
        .flat_map(|group| group.items.iter())
        .collect::<HashSet<&String>>()
        .len()
}

/// `SBL0003  <message>`, or an unplaced cause's category and its first constructs.
fn row_text(group: &RefusalGroup, code_width: usize) -> String {
    let code: &str = group.refusal.code.as_deref().unwrap_or("");
    let text: String = if group.unplaced {
        let names: Vec<String> = group.origins.iter().map(origin_name).collect();
        let shown: usize = names.len().min(SUMMARY_CONSTRUCTS);
        let mut text: String = format!("{}: {}", group.refusal.category, names[..shown].join(", "));
        if names.len() > shown {
            text.push_str(&format!(" +{}", names.len() - shown));
        }
        text
    } else {
        group_message(group)
    };
    if code_width == 0 {
        return format!("  {text}");
    }
    format!("  {code:<code_width$}  {text}")
}

/// A row with its counts and help mark laid out to `columns`.
fn row(left: &str, right: &str, columns: usize, style: CliStyle) -> String {
    let width: usize = left.chars().count() + right.chars().count();
    let gap: usize = columns.saturating_sub(width).max(MIN_COUNT_GAP);
    format!("{left}{}{}", " ".repeat(gap), style.muted(right))
}

/// `  [n] <help>` wrapped at `wrap`, never inside a `code` span.
fn help_note(number: usize, help: &str, (wrap, style): (usize, CliStyle)) -> Vec<String> {
    let mark: String = format!("  [{number}] ");
    let indent: String = " ".repeat(mark.chars().count());
    let width: usize = wrap.max(MIN_WIDTH + indent.len());
    text_wrap(&keep_code_whole(help), width, ("", &indent), false)
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let line: String = unwrap_code(line);
            if index == 0 {
                format!("{}{line}", style.muted(&mark))
            } else {
                line
            }
        })
        .collect()
}

/// Internal errors and defects print in full, each help and note once.
fn internal_lines(section: &[&RefusalGroup], block: &BlockStyle<'_>) -> Vec<String> {
    let mut seen: SeenTexts = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    for group in section {
        let (block_lines, _) = group_lines(group, block, &mut seen);
        lines.extend(block_lines.iter().map(|line| format!("  {line}")));
    }
    lines
}

/// One row per cause, the first `SUMMARY_ROWS` of a longer section, then the helps it adds to `helps`.
fn cause_lines(
    (kind, section): (RefusalKind, &[&RefusalGroup]),
    mut helps: Vec<String>,
    block: &BlockStyle<'_>,
) -> (Vec<String>, Vec<String>) {
    let (nouns, columns, style) = (block.nouns, block.columns, block.style);
    let shown: usize = if section.len() <= SUMMARY_ROWS + 1 {
        section.len()
    } else {
        SUMMARY_ROWS
    };
    let code_width: usize = section[..shown]
        .iter()
        .map(|group| group.refusal.code.as_deref().map_or(0, str::len))
        .max()
        .unwrap_or(0);
    let first_help: usize = helps.len();
    let mut lines: Vec<String> = Vec::new();
    for group in &section[..shown] {
        let mut right: String = group_counts(group, nouns);
        if kind != RefusalKind::Gap
            && let Some(help) = &group.refusal.help
        {
            let number: usize = match helps.iter().position(|seen| seen == help) {
                Some(index) => index + 1,
                None => {
                    helps.push(help.clone());
                    helps.len()
                }
            };
            right.push_str(&format!("  [{number}]"));
        }
        lines.push(row(&row_text(group, code_width), &right, columns, style));
    }
    if shown < section.len() {
        let rest: &[&RefusalGroup] = &section[shown..];
        lines.push(style.muted(&format!(
            "  +{} more causes \u{00b7} {}",
            rest.len(),
            plural(item_count(rest), nouns)
        )));
    }
    for (index, help) in helps.iter().enumerate().skip(first_help) {
        lines.extend(help_note(index + 1, help, (block.wrap, style)));
    }
    (lines, helps)
}

/// `Can't run locally (N tests):`, its split, then one section per kind; empty with none.
#[must_use]
pub(crate) fn render_refusal_summary(
    decisions: &[RunOnDecision],
    (nouns, full_report): ((&str, &str), &str),
    (columns, style): (Option<usize>, CliStyle),
) -> String {
    let refused: Vec<&RunOnDecision> = decisions
        .iter()
        .filter(|decision| !decision.refusals.is_empty())
        .collect();
    if refused.is_empty() {
        return String::new();
    }
    let groups: Vec<RefusalGroup> = group_refusals(&refused);
    let block: BlockStyle<'_> = BlockStyle {
        errors: true,
        nouns,
        verbose: false,
        columns: columns.unwrap_or(REPORT_FALLBACK_COLUMNS),
        wrap: columns.unwrap_or(UNWRAPPED_COLUMNS),
        style,
    };
    let mut lines: Vec<String> = vec![
        String::new(),
        style.warning_strong(&format!(
            "{CANNOT_RUN_LOCALLY_TITLE} ({}):",
            plural(refused.len(), nouns)
        )),
    ];
    lines.push(split_line(&refused, style));
    let mut helps: Vec<String> = Vec::new();
    for kind in REFUSAL_KINDS {
        let section: Vec<&RefusalGroup> = groups
            .iter()
            .filter(|group| refusal_kind(&group.refusal) == kind)
            .collect();
        if section.is_empty() {
            continue;
        }
        lines.push(String::new());
        lines.push(style.section(&format!(
            "{} ({}):",
            kind_title(kind),
            plural(item_count(&section), nouns)
        )));
        if matches!(kind, RefusalKind::Internal | RefusalKind::Defect) {
            lines.extend(internal_lines(&section, &block));
            continue;
        }
        let (rows, kept) = cause_lines((kind, &section), helps, &block);
        lines.extend(rows);
        helps = kept;
    }
    lines.push(String::new());
    lines.push(style.muted(&format!(
        "  Every cause in full: {full_report} or --verbose; every {}: --json (refusals[].tests).",
        nouns.0
    )));
    format!("{}\n", lines.join("\n"))
}
