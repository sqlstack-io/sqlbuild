//! The model sinks a selection names itself, rather than reaches through their models.

use crate::graph::_helpers::run_selectors::run_results;
use crate::graph::_helpers::selectors::{Keys, job, job_folder, model_sinks, tokens, whole_job};
use crate::graph::models::ProjectGraph;
use dagnet_core::text::main::glob_match::glob_match;
use dagnet_selector_syntax::selector::constants::{
    FAILED_KIND, INTERSECTION_SEPARATOR, JOB_GROUP_KIND, JOB_KIND, JOBPATH_KIND, NODE_KIND_KIND,
    SINK_RESOURCE,
};
use dagnet_selector_syntax::selector::main::parse_selector::parse_selector as parse;
use dagnet_selector_syntax::selector::models::ParsedSelector;

/// The sinks `select` names with `sink:<model>.<sink>`, a glob of it, or `kind:sink`, less those `exclude` reaches; a sink a selector reaches through its model, as `orders` or `orders+` do, is not named.
pub(crate) fn named_sinks(graph: &ProjectGraph, select: &[String], exclude: &[String]) -> Keys {
    let sinks = || {
        graph
            .names
            .iter()
            .map(|(_, key)| key)
            .filter(|key| key.0 == SINK_RESOURCE)
    };
    let mut named: Keys = Keys::new();
    for part in parts(select) {
        match parse(part) {
            Ok(ParsedSelector::Kind { kind, value, .. }) if kind == SINK_RESOURCE => {
                named.extend(sinks().filter(|key| glob_match(&key.1, &value)).cloned());
            }
            Ok(ParsedSelector::Kind { kind, value, .. })
                if kind == NODE_KIND_KIND && value == SINK_RESOURCE =>
            {
                named.extend(sinks().cloned());
            }
            _ => {}
        }
    }
    let mut excluded: Keys = tokens(graph, exclude).unwrap_or_default();
    excluded.extend(model_sinks(graph, &excluded));
    named.difference(&excluded).cloned().collect()
}

/// The sinks `select` names itself: as [`named_sinks`] does, through the whole jobs and job groups it selects, whose own selectors name them ([`ProjectGraph::job_sinks`]), or as `failed:` names a past run's failed sinks; `run:` and `skipped:` reach a run's sinks through their models, since a run doesn't record which sinks it named.
pub(crate) fn selection_named_sinks(graph: &ProjectGraph, select: &[String]) -> Keys {
    let mut named: Keys = named_sinks(graph, select, &[]);
    let jobs = graph.job_sinks.as_ref();
    for token in select
        .iter()
        .flat_map(|selector| selector.split_whitespace())
    {
        if whole_job(graph, token)
            && let Ok(ParsedSelector::Kind { kind, value, .. }) = parse(token)
        {
            let sinks = match kind.as_str() {
                JOB_KIND => job(graph, jobs, &value, false),
                JOB_GROUP_KIND => job(graph, jobs, &value, true),
                JOBPATH_KIND => job_folder(graph, jobs, &value),
                _ => jobs
                    .and_then(|jobs| jobs.get(&value).cloned())
                    .unwrap_or_else(|| Ok(Keys::new())),
            };
            named.extend(sinks.unwrap_or_default());
        }
    }
    for part in parts(select) {
        if let Ok(ParsedSelector::Kind { kind, value, .. }) = parse(part)
            && kind == FAILED_KIND
        {
            let selected: Keys = run_results(graph, (&kind, &value)).unwrap_or_default();
            named.extend(selected.into_iter().filter(|key| key.0 == SINK_RESOURCE));
        }
    }
    named
}

/// Each comma part of each whitespace-separated token of `selectors`.
fn parts(selectors: &[String]) -> impl Iterator<Item = &str> {
    selectors
        .iter()
        .flat_map(|selector| selector.split_whitespace())
        .flat_map(|token| token.split(INTERSECTION_SEPARATOR))
}
