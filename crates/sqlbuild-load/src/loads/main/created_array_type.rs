//! The type SQLLoad creates for a declared logical array type, which SQLBuild analyses the column as.

use sqlload::column_types::main::parse_type::parse_type;
use sqlload::column_types::models::{ColumnType, Warehouse};

use crate::loads::_helpers::column_types::created_type;

/// The type SQLLoad creates in `warehouse` for `declared` when it is one of SQLLoad's logical arrays, such as `array(float)`; `None` for any other type, `native("ARRAY")` included.
pub fn created_array_type(declared: &str, warehouse: Warehouse) -> Option<String> {
    match parse_type(declared.trim(), &[warehouse]) {
        Ok(parsed) if matches!(parsed.column_type, ColumnType::Array(_)) => {
            created_type(declared, warehouse)
        }
        Ok(_not_an_array) => None,
        Err(_refused) => None,
    }
}
