//! Jobs and job groups resolved once on the graph, so `job:` selects what the job publishes.

use std::collections::BTreeMap;

use crate::graph::_helpers::named_sinks::named_sinks;
use crate::graph::_helpers::selectors::{Keys, is_function, resolve, tokens};
use crate::graph::constants::{UNKNOWN_NAME_CODE, UNMAPPED_KIND_CODE};
use crate::graph::models::{JobSelection, ProjectGraph};
use dagnet_selector_syntax::selector::constants::{
    EXPANSION_MARKER, INTERSECTION_SEPARATOR, PATH_SEPARATOR, SINK_RESOURCE,
};
use dagnet_selector_syntax::selector::errors::SelectorError;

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
    graph.job_sinks = None;
    graph.job_groups = catalog
        .iter()
        .filter(|(_, selection)| {
            matches!(
                selection,
                JobSelection::JobGroup { .. } | JobSelection::Resolved { group: true, .. }
            )
        })
        .map(|(name, _)| name.clone())
        .collect();
    graph.job_files = catalog
        .iter()
        .filter_map(|(name, selection)| match selection {
            JobSelection::Job { file, .. } | JobSelection::Resolved { file, .. } => {
                Some((name.clone(), file.clone()))
            }
            JobSelection::JobGroup { .. } | JobSelection::Unselectable { .. } => None,
        })
        .collect();
    let mut resolved: BTreeMap<String, Result<Keys, SelectorError>> = BTreeMap::new();
    for (name, selection) in &catalog {
        let keys: Result<Keys, SelectorError> = match selection {
            JobSelection::Job {
                select, exclude, ..
            } => resolve_job(&graph, select, exclude),
            JobSelection::Resolved { keys, .. } => Ok(keys.iter().cloned().collect()),
            JobSelection::Unselectable { reason } => Err(SelectorError {
                code: UNMAPPED_KIND_CODE,
                message: format!("job '{name}' {reason}"),
                help: None,
            }),
            JobSelection::JobGroup { .. } => continue,
        };
        resolved.insert(name.clone(), keys);
    }
    for (name, selection) in &catalog {
        if let JobSelection::JobGroup { members } = selection {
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
    let mut functions: BTreeMap<String, Keys> = BTreeMap::new();
    for (name, selection) in &catalog {
        let (select, exclude) = match selection {
            JobSelection::Job {
                written: Some((select, exclude)),
                ..
            }
            | JobSelection::Job {
                select, exclude, ..
            }
            | JobSelection::Resolved {
                written: Some((select, exclude)),
                ..
            } => (select, exclude),
            _ => continue,
        };
        let selects_functions: bool = resolved
            .get(name)
            .is_some_and(|keys| keys.as_ref().is_ok_and(|keys| keys.iter().any(is_function)));
        if selects_functions {
            functions.insert(name.clone(), named_functions(&graph, select, exclude));
        }
    }
    graph.job_sinks = Some(job_sinks(&graph, &catalog));
    graph.jobs = Some(resolved);
    graph.job_functions = Some(functions);
    graph
}

/// The sinks each job's selectors name, and each job group's members', for [`ProjectGraph::job_sinks`]; a job whose selectors aren't known names every sink it selects.
fn job_sinks(
    graph: &ProjectGraph,
    catalog: &BTreeMap<String, JobSelection>,
) -> BTreeMap<String, Result<Keys, SelectorError>> {
    let mut sinks: BTreeMap<String, Keys> = BTreeMap::new();
    for (name, selection) in catalog {
        let named: Keys = match selection {
            JobSelection::Job {
                written: Some((select, exclude)),
                ..
            }
            | JobSelection::Job {
                select, exclude, ..
            }
            | JobSelection::Resolved {
                written: Some((select, exclude)),
                ..
            } => named_sinks(graph, select, exclude),
            JobSelection::Resolved { keys, .. } => keys
                .iter()
                .filter(|key| key.0 == SINK_RESOURCE)
                .cloned()
                .collect(),
            JobSelection::JobGroup { .. } | JobSelection::Unselectable { .. } => continue,
        };
        sinks.insert(name.clone(), named);
    }
    for (name, selection) in catalog {
        if let JobSelection::JobGroup { members } = selection {
            let named: Keys = members
                .iter()
                .filter_map(|member| sinks.get(member))
                .flatten()
                .cloned()
                .collect();
            sinks.insert(name.clone(), named);
        }
    }
    sinks
        .into_iter()
        .map(|(name, named)| (name, Ok(named)))
        .collect()
}

/// The functions `select` names, less those `exclude` reaches, without `+` or a path walking the graph to them; a function a selection only needs, or reaches upstream, is not among them.
pub(crate) fn named_functions(graph: &ProjectGraph, select: &[String], exclude: &[String]) -> Keys {
    let mut named: Vec<String> = Vec::new();
    for selector in select {
        named.extend(selector.split_whitespace().filter_map(unwalked));
    }
    let excluded: Keys = sql_keys(graph, exclude);
    sql_keys(graph, &named)
        .into_iter()
        .filter(|key| is_function(key) && !excluded.contains(key))
        .collect()
}

/// The keys of each token the SQL graph resolves. A token the SQL graph cannot resolve, such as a Python node's name, cannot name a function.
fn sql_keys(graph: &ProjectGraph, selectors: &[String]) -> Keys {
    let mut keys: Keys = Keys::new();
    for token in selectors
        .iter()
        .flat_map(|selector| selector.split_whitespace())
    {
        match tokens(graph, &[token.to_owned()]) {
            Ok(resolved) => keys.extend(resolved),
            Err(SelectorError { .. }) => continue,
        }
    }
    keys
}

/// `token` with each part's `+` markers removed, or `None` when a part is a path, which walks the graph.
fn unwalked(token: &str) -> Option<String> {
    let parts: Option<Vec<&str>> = token
        .split(INTERSECTION_SEPARATOR)
        .map(|part| (!part.contains(PATH_SEPARATOR)).then(|| part.trim_matches(EXPANSION_MARKER)))
        .collect();
    parts.map(|parts| parts.join(&INTERSECTION_SEPARATOR.to_string()))
}
