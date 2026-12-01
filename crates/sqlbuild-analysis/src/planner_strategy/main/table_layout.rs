//! The plan rows of a model's table layout blocks.

use crate::planner_strategy::_helpers::layout_fields::{
    layout_block_note, physical_layout_warning,
};
use crate::planner_strategy::models::{MaterializationType, WarningRow};

/// A pending layout change's warning, then the note naming the block the target applies.
pub fn table_layout_rows(
    model_name: &str,
    (materialization, table_recreated): (MaterializationType, bool),
    (applied_block, present_blocks): (Option<&str>, &[&str]),
    metadata_json: (Option<&str>, Option<&str>),
) -> Vec<WarningRow> {
    physical_layout_warning(
        model_name,
        (materialization, table_recreated),
        applied_block,
        metadata_json,
    )
    .into_iter()
    .chain(layout_block_note(applied_block, present_blocks))
    .collect()
}
