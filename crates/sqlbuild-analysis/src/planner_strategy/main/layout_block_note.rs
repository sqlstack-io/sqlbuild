//! The plan note naming which of a model's table layout blocks the target applies.

use sqlbuild_core::constants::TABLE_LAYOUT_NOTE_CODE;

use crate::planner_strategy::models::{WarningRow, WarningSeverity};

/// The note of a model with layout blocks: the one its adapter applies, and the others it does not.
pub fn layout_block_note(
    applied_block: Option<&str>,
    present_blocks: &[&str],
) -> Option<WarningRow> {
    if present_blocks.is_empty() {
        return None;
    }
    let applied: Option<&str> = applied_block.filter(|block| present_blocks.contains(block));
    let others: Vec<String> = present_blocks
        .iter()
        .filter(|block| Some(**block) != applied)
        .map(|block| format!("{block} (...)"))
        .collect();
    let applies: String = match applied {
        Some(block) => format!("applies its {block} (...) table layout"),
        None => "applies no table layout".to_owned(),
    };
    let message: String = match others.as_slice() {
        [] => applies,
        [other] => format!("{applies}; {other} is for another adapter and not applied"),
        _ => format!(
            "{applies}; {} are for other adapters and not applied",
            others.join(", ")
        ),
    };
    Some(WarningRow {
        severity: WarningSeverity::Info,
        message,
        code: Some(TABLE_LAYOUT_NOTE_CODE),
    })
}
