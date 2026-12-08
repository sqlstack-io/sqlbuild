use crate::planner_changes::models::{
    Backfill, BackfillAction, NameSpan, SchemaChangeKind, SchemaColumnSource, SchemaColumns,
    SchemaFindingRow,
};

pub(super) fn backfill(action: BackfillAction, duration: Option<&str>) -> Backfill {
    Backfill {
        action,
        duration: duration.map(str::to_owned),
    }
}

pub(super) fn finding(
    (kind, name, source): (SchemaChangeKind, &str, SchemaColumnSource),
    expected_type: Option<&str>,
    actual_type: Option<&str>,
) -> SchemaFindingRow {
    SchemaFindingRow {
        kind,
        column_name: name.to_owned(),
        source,
        expected_type: expected_type.map(str::to_owned),
        actual_type: actual_type.map(str::to_owned),
    }
}

pub(super) fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(left, right)| ((*left).to_owned(), (*right).to_owned()))
        .collect()
}

/// Case-insensitive type equality, as a stand-in for the adapter's type normalization.
pub(super) fn types_equal(left: &str, right: &str) -> Result<bool, ()> {
    Ok(left.eq_ignore_ascii_case(right))
}

/// The span of the one quoted `name` in an ASCII query.
pub(super) fn quoted_span(query_sql: &str, name: &str) -> NameSpan {
    let start: usize = query_sql.find(&format!("\"{name}\"")).unwrap_or_default() + 1;
    NameSpan {
        start,
        end: start + name.len(),
        name: name.to_owned(),
    }
}

/// `declared` as a contract column over a selected `order_id` stored as `order_id`, beside a removed `Old_Col`.
pub(super) fn case_only_columns(declared: &str) -> SchemaColumns {
    SchemaColumns {
        yml: pairs(&[(declared, "BIGINT")]),
        inferred: Some(vec![("order_id".to_owned(), Some("BIGINT".to_owned()))]),
        warehouse: pairs(&[("order_id", "BIGINT"), ("Old_Col", "TEXT")]),
    }
}

pub(super) fn removed_old_col() -> Vec<SchemaFindingRow> {
    vec![finding(
        (
            SchemaChangeKind::ColumnRemoved,
            "Old_Col",
            SchemaColumnSource::Yml,
        ),
        None,
        Some("TEXT"),
    )]
}
