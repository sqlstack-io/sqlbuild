//! Parse migration SQL with the dialect's native parser.

use serde_json::Value;

use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::AnalysisRoute;

/// The one statement of `sql` as a JSON tree; `None` when `dialect`'s native parser cannot read it whole.
pub(crate) fn parse(sql: &str, dialect: &str) -> Result<Option<Value>, String> {
    let AnalysisRoute::Native(module) = analysis_route(Some(dialect)) else {
        return Ok(None);
    };
    let Ok(statement) = module.read_whole(sql) else {
        return Ok(None);
    };
    serde_json::to_value(statement)
        .map(Some)
        .map_err(|error| error.to_string())
}
