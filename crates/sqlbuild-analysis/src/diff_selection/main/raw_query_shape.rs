//! Read one raw diff query whole with its dialect's SQLBabel parser and report its shape.

use sqlbabel_syntax::{Expression, ExpressionWalk};

use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::AnalysisRoute;
use crate::diff_selection::constants::RAW_QUERY_READ_ONLY_ROOTS;
use crate::diff_selection::models::RawQueryShape;

/// The query's shape, or why the dialect's parser cannot read it as one whole statement.
pub fn raw_query_shape(sql: &str, dialect: &str) -> Result<RawQueryShape, String> {
    let AnalysisRoute::Native(module) = analysis_route(Some(dialect)) else {
        return Err(format!("SQLBabel has no parser for dialect '{dialect}'"));
    };
    let root: Expression = module.read_whole(sql).map_err(|gap| gap.message)?;
    let root_key: String = root.variant_name().to_owned();
    let node_keys: Vec<String> = if RAW_QUERY_READ_ONLY_ROOTS.contains(&root_key.as_str()) {
        root.dfs()
            .map(|node| node.variant_name().to_owned())
            .collect()
    } else {
        Vec::new()
    };
    let writes_or_locks: bool = root.dfs().any(|node| match node {
        Expression::Select(select) => select.into.is_some() || !select.locks.is_empty(),
        _ => false,
    });
    Ok(RawQueryShape {
        root_key,
        node_keys,
        writes_or_locks,
    })
}
