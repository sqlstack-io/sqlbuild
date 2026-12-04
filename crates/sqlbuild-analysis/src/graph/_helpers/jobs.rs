//! Jobs and job groups resolved once on the graph, so `job:` selects what the job publishes.

use std::collections::BTreeMap;

use crate::graph::_helpers::selectors::{Keys, is_function, resolve, tokens};
use crate::graph::constants::{
    EXPANSION_MARKER, INTERSECTION_SEPARATOR, PATH_SEPARATOR, UNKNOWN_NAME_CODE, UNMAPPED_KIND_CODE,
};
use crate::graph::errors::SelectorError;
use crate::graph::models::{JobSelection, ProjectGraph};

/// Resolve every job on the graph without jobs attached, as publication does, then attach them.
pub(crate) fn attach(graph: ProjectGraph, catalog: BTreeMap<String, JobSelection>) -> ProjectGraph {
    attach_with(graph, catalog, |graph, select, exclude| {
        resolve(graph, select, exclude).map(|keys| keys.into_iter().collect())
    })
}

/// [`attach`] with each job's selectors resolved by `resolve_job` on the graph without jobs.
pub(crate) fn attach_with(
    mut graph: ProjectGraph,
    catalog: BTreeMap<String, JobSelection>,
    resolve_job: impl Fn(&ProjectGraph, &[String], &[String]) -> Result<Keys, SelectorError>,
) -> ProjectGraph {
    graph.jobs = None;
    let mut resolved: BTreeMap<String, Result<Keys, SelectorError>> = BTreeMap::new();
    for (name, selection) in &catalog {
        let keys: Result<Keys, SelectorError> = match selection {
            JobSelection::Job { select, exclude } => resolve_job(&graph, select, exclude),
            JobSelection::Resolved { keys } => Ok(keys.iter().cloned().collect()),
            JobSelection::Unselectable { reason } => Err(SelectorError {
                code: UNMAPPED_KIND_CODE,
                message: format!("job '{name}' selects no nodes: {reason}"),
                help: None,
            }),
            JobSelection::Group { .. } => continue,
        };
        resolved.insert(name.clone(), keys);
    }
    for (name, selection) in &catalog {
        if let JobSelection::Group { members } = selection {
            let mut keys: Keys = Keys::new();
            let mut failure: Option<SelectorError> = None;
            for member in members {
                match resolved.get(member) {
                    Some(Ok(member_keys)) => keys.extend(member_keys.iter().cloned()),
                    Some(Err(error)) => failure = failure.or_else(|| Some(error.clone())),
                    None => {
                        failure = failure.or_else(|| {
                            Some(SelectorError {
                                code: UNKNOWN_NAME_CODE,
                                message: format!("job group '{name}' names unknown job '{member}'"),
                                help: None,
                            })
                        });
                    }
                }
            }
            resolved.insert(name.clone(), failure.map_or(Ok(keys), Err));
        }
    }
    let functions: BTreeMap<String, Keys> = catalog
        .iter()
        .filter_map(|(name, selection)| match selection {
            JobSelection::Job { select, exclude } => {
                Some((name.clone(), named_functions(&graph, select, exclude)))
            }
            _ => None,
        })
        .collect();
    graph.jobs = Some(resolved);
    graph.job_functions = Some(functions);
    graph
}

/// The functions `select` names, less those `exclude` reaches, without `+` or a path walking the graph to them; a function a selection only needs, or reaches upstream, is not among them.
pub(crate) fn named_functions(graph: &ProjectGraph, select: &[String], exclude: &[String]) -> Keys {
    let reached = |tokens_of: Vec<String>| -> Keys {
        tokens_of
            .iter()
            .filter_map(|token| tokens(graph, std::slice::from_ref(token)).ok())
            .flatten()
            .collect()
    };
    let split = |selectors: &[String]| -> Vec<String> {
        selectors
            .iter()
            .flat_map(|selector| selector.split_whitespace().map(str::to_owned))
            .collect()
    };
    let excluded: Keys = reached(split(exclude));
    reached(
        split(select)
            .iter()
            .filter_map(|token| unwalked(token))
            .collect(),
    )
    .into_iter()
    .filter(|key| is_function(key) && !excluded.contains(key))
    .collect()
}

/// `token` with each part's `+` markers removed, or `None` when a part is a path, which walks the graph.
fn unwalked(token: &str) -> Option<String> {
    let parts: Option<Vec<&str>> = token
        .split(INTERSECTION_SEPARATOR)
        .map(|part| (!part.contains(PATH_SEPARATOR)).then(|| part.trim_matches(EXPANSION_MARKER)))
        .collect();
    parts.map(|parts| parts.join(&INTERSECTION_SEPARATOR.to_string()))
}
