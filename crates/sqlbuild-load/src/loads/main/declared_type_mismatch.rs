//! Whether a declared column type is the type SQLLoad creates for it.

use sqlload::column_types::models::Warehouse;

use crate::loads::_helpers::column_types::{created_type, declarable, pinned_type};
use crate::loads::main::created_array_type::created_array_type;
use crate::loads::models::TypeMismatch;

/// The first of `columns` whose declared type SQLLoad creates in `warehouse` as one `same` calls another; types SQLLoad refuses are its own error, and a logical array such as `array(float)` is analysed as the type SQLLoad creates for it.
pub fn declared_type_mismatch(
    columns: &[(String, String)],
    warehouse: Warehouse,
    same: impl Fn(&str, &str) -> bool,
) -> Option<TypeMismatch> {
    columns.iter().find_map(|(column, declared)| {
        if created_array_type(declared, warehouse).is_some() {
            return None;
        }
        let created: String = created_type(declared, warehouse)?;
        (!same(pinned_type(declared), &created)).then(|| TypeMismatch {
            column: column.clone(),
            declared: declared.clone(),
            declare: declarable(&created, warehouse),
            created,
        })
    })
}
