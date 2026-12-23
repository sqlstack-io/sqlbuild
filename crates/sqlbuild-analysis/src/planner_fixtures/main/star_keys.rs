//! Fixture dependencies selected by star projections.

use std::collections::HashSet;

use dagnet_core::text::main::python_casefold::python_casefold;
use sqlbuild_sql_walk::star_sources::main::star_relations::star_relations;

use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::AnalysisRoute;
use crate::planner_fixtures::_helpers::stub_markers::stub_markers;
use crate::planner_fixtures::models::FixtureStarRelation;

/// The relations a star in the model's output takes every column of, through its CTEs and derived tables.
pub fn star_keys(
    sql: &str,
    relations: &[FixtureStarRelation],
    dialect: Option<&str>,
    proven_inputs: Option<&[String]>,
) -> Vec<(String, String)> {
    if let Some(inputs) = proven_inputs {
        let names: HashSet<String> = inputs.iter().map(|name| python_casefold(name)).collect();
        return relations
            .iter()
            .filter(|relation| names.contains(&python_casefold(&relation.key.1)))
            .map(|relation| relation.key.clone())
            .collect();
    }
    if !relations
        .iter()
        .any(|relation| !relation.columns.is_empty())
    {
        return Vec::new();
    }
    let AnalysisRoute::Native(module) = analysis_route(dialect) else {
        return Vec::new();
    };
    let Ok(sql) = stub_markers(sql) else {
        return Vec::new();
    };
    let Ok(statement) = module.read_whole(&sql) else {
        return Vec::new();
    };
    let names: HashSet<String> = star_relations(&statement, module.profile())
        .iter()
        .map(|name| python_casefold(name))
        .collect();
    relations
        .iter()
        .filter(|relation| names.contains(&python_casefold(&relation.key.1)))
        .map(|relation| relation.key.clone())
        .collect()
}
