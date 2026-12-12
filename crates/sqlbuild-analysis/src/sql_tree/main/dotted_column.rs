//! `dotted_column`: a column read, however the dialect's parser shapes its dotted name.

use sqlbabel_syntax::Expression;

use crate::sql_tree::models::DottedColumn;

/// The column `expression` reads: a `Column`, field accesses over one, or DuckDB's `NamePath`, whose first part is read as the qualifier.
pub fn dotted_column(expression: &Expression) -> Option<DottedColumn<'_>> {
    match expression {
        Expression::Column(column) => Some(DottedColumn {
            qualifier: column.table.as_ref(),
            column: &column.name,
            fields: Vec::new(),
        }),
        Expression::Dot(dot) => {
            let mut read: DottedColumn<'_> = dotted_column(&dot.this)?;
            read.fields.push(&dot.field);
            Some(read)
        }
        Expression::NamePath(path) => {
            let [qualifier, column, fields @ ..] = path.parts.as_slice() else {
                return None;
            };
            Some(DottedColumn {
                qualifier: Some(qualifier),
                column,
                fields: fields.iter().collect(),
            })
        }
        _ => None,
    }
}
