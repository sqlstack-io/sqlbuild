//! Resolve every reference to one relation column, with the spans a rename rewrites.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use sqlbuild_sql_walk::column_sites::main::column_sites::column_sites;
use sqlbuild_sql_walk::column_sites::models::{ColumnSites, ColumnTarget};
use sqlbuild_sql_walk::direct_uses::models::UsageTable;

use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::AnalysisRoute;

#[derive(Deserialize)]
struct ReferenceRequest {
    sql: String,
    #[serde(default)]
    dialect: Option<String>,
    schema: RequestSchema,
    column: String,
    #[serde(default)]
    target_tables: Vec<String>,
    #[serde(default)]
    target_ctes: Vec<String>,
    #[serde(default)]
    output_ctes: Vec<String>,
}

#[derive(Deserialize)]
struct RequestSchema {
    #[serde(default)]
    tables: Vec<RequestTable>,
}

#[derive(Deserialize)]
struct RequestTable {
    name: String,
    #[serde(default)]
    columns: Vec<RequestColumn>,
}

#[derive(Deserialize)]
struct RequestColumn {
    name: String,
}

#[derive(Default, Serialize)]
struct ReferenceResponse {
    parsed: bool,
    #[serde(flatten)]
    sites: ColumnSites,
}

/// The sites of the request's column in its SQL; unparsed when the dialect's parser cannot read the SQL whole.
pub(crate) fn analyze_json(request_json: &str) -> Result<String, String> {
    let request: ReferenceRequest =
        serde_json::from_str(request_json).map_err(|error| error.to_string())?;
    let response: ReferenceResponse = analysed(&request).unwrap_or_default();
    serde_json::to_string(&response).map_err(|error| error.to_string())
}

fn analysed(request: &ReferenceRequest) -> Option<ReferenceResponse> {
    let AnalysisRoute::Native(module) = analysis_route(request.dialect.as_deref()) else {
        return None;
    };
    let Ok(parsed) = module.parse(&request.sql) else {
        return None;
    };
    if !parsed.gaps.is_empty() {
        return None;
    }
    let tables: Vec<UsageTable> = request.schema.tables.iter().map(usage_table).collect();
    let target = ColumnTarget {
        column: request.column.to_lowercase(),
        tables: &tables,
        target_tables: lowered(&request.target_tables),
        target_ctes: lowered(&request.target_ctes),
        output_ctes: lowered(&request.output_ctes),
    };
    Some(ReferenceResponse {
        parsed: true,
        sites: column_sites(&parsed.statements, &target, module.profile()),
    })
}

fn usage_table(table: &RequestTable) -> UsageTable {
    UsageTable {
        name: table.name.clone(),
        columns: table
            .columns
            .iter()
            .map(|column| column.name.clone())
            .collect(),
    }
}

fn lowered(names: &[String]) -> HashSet<String> {
    names.iter().map(|name| name.to_lowercase()).collect()
}
