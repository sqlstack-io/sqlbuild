//! Query-type prefixes, Python whitespace and CREATE statement parsing.

use sqlbabel_syntax::Expression;

use crate::analysis_route::constants::SNOWFLAKE_DIALECT;
use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::AnalysisRoute;
use crate::snowflake_cost::constants::{CREATE_VARIANT_PREFIX, DYNAMIC_TABLE_MODIFIER, TABLE_KIND};

pub(crate) fn of_kind(query_type: &str, kind: &str) -> bool {
    query_type == kind
        || query_type
            .strip_prefix(kind)
            .is_some_and(|rest| rest.starts_with('_'))
}

/// Python's `str.isspace` for one character.
pub(crate) fn python_space(character: char) -> bool {
    character.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&character)
}

/// Whether a CREATE statement's text reads whole as one definition that needs no warehouse.
pub(crate) fn metadata_only_create(query_text: &str) -> bool {
    let AnalysisRoute::Native(snowflake) = analysis_route(Some(SNOWFLAKE_DIALECT)) else {
        return false;
    };
    let Ok(statement) = snowflake.read_whole(query_text) else {
        return false;
    };
    match statement {
        Expression::CreateTable(table) => {
            !(table.as_select.is_some()
                || table.clone_source.is_some()
                || table.using_template.is_some()
                || table.table_modifier.as_deref().unwrap_or("").to_uppercase()
                    == DYNAMIC_TABLE_MODIFIER)
        }
        Expression::CreateObject(object) => {
            let words: Vec<&str> = object.kind.split_whitespace().collect();
            let table: bool = words.last() == Some(&TABLE_KIND);
            !((table && object.body.is_some())
                || words.contains(&DYNAMIC_TABLE_MODIFIER)
                || !object.source.is_empty())
        }
        Expression::CreateView(view) if view.materialized => false,
        statement => statement.variant_name().starts_with(CREATE_VARIANT_PREFIX),
    }
}
