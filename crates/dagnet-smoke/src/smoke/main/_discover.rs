//! Read the tiny host's asset and check declarations and pass their edges to Stage 1.

use std::collections::BTreeMap;
use std::error::Error;

use dagnet_discovery::node_units::main::node_unit_module::node_unit_module;
use dagnet_discovery::node_units::models::UnitStatementKind;
use dagnet_planner::plan::main::core_plan::core_plan;
use serde_json::{Value, json};

use crate::smoke::constants::ASSET;

pub(super) fn discover(source: &str) -> Result<Value, Box<dyn Error>> {
    let module = node_unit_module(source, (3, 12)).ok_or("invalid project.py")?;
    let mut kinds: BTreeMap<String, String> = BTreeMap::new();
    let mut upstream: Vec<(String, Vec<String>)> = Vec::new();
    for statement in module.statements {
        let UnitStatementKind::Function(function) = statement.kind else {
            continue;
        };
        for decorator in function.decorators {
            if !matches!(decorator.name.as_str(), ASSET | "check") {
                continue;
            }
            if kinds
                .insert(function.name.clone(), decorator.name)
                .is_some()
            {
                return Err(format!("duplicate node: {}", function.name).into());
            }
            upstream.push((function.name.clone(), decorator.depends_on));
        }
    }
    if kinds.is_empty() {
        return Err("project declares no nodes".into());
    }
    for (_, dependencies) in &upstream {
        for name in dependencies {
            if !kinds.contains_key(name) {
                return Err(format!("unknown dependency: {name}").into());
            }
        }
    }
    let plan = core_plan(&upstream).map_err(|cycle| format!("cycle: {cycle:?}"))?;
    Ok(
        json!({"order": plan.order, "downstream": plan.downstream, "upstream": upstream, "kinds": kinds}),
    )
}
