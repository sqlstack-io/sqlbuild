//! The layout block a target's SQL dialect applies.

use crate::model_validation::constants::{
    LAYOUT_BLOCK_KEYS, SQLSERVER_DIALECT, SQLSERVER_LAYOUT_BLOCK,
};

/// The block named after the dialect's warehouse, or `None` when the warehouse has none.
#[must_use]
pub fn layout_block_for_dialect(dialect: &str) -> Option<&'static str> {
    if dialect == SQLSERVER_DIALECT {
        return Some(SQLSERVER_LAYOUT_BLOCK);
    }
    LAYOUT_BLOCK_KEYS
        .into_iter()
        .find(|block| *block == dialect)
}
