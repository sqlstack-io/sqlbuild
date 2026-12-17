use std::collections::HashMap;

use sqlbuild_core::graph_walk::main::find_cycle::find_cycle;

/// The first cycle among SQL macros calling each other, as names from the first to itself again.
pub fn sql_macro_cycle(calls: &[(String, Vec<String>)]) -> Option<Vec<String>> {
    let graph: HashMap<&str, &[String]> = calls
        .iter()
        .map(|(name, called)| (name.as_str(), called.as_slice()))
        .collect();
    let path: Vec<&str> = find_cycle(calls.iter().map(|(name, _)| name.as_str()), |name| {
        graph
            .get(name)
            .copied()
            .unwrap_or_default()
            .iter()
            .map(String::as_str)
    })?;
    let repeated: &str = path.last()?;
    let start: usize = path.iter().position(|seen| *seen == repeated)?;
    Some(
        path[start..]
            .iter()
            .map(|seen| (*seen).to_owned())
            .collect(),
    )
}
