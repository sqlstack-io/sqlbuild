//! Python's planner selector grammar and resolution over the project graph.

use std::collections::{BTreeSet, HashSet};
use std::convert::Infallible;

use crate::assembly::project::types::ObjectKey;
use crate::graph::_helpers::run_selectors::{audit, run_results};
use crate::graph::constants::{
    AUDIT_KIND, EMPTY_SELECTOR_CODE, EMPTY_VALUE_CODE, EXPANSION_MARKER, FOLDER_SEPARATOR,
    FUNCTION_KIND_ALIAS, INTERSECTION_SEPARATOR, JOB_GROUP_KIND, JOB_KIND, JOBPATH_KIND, JOBS_ROOT,
    KIND_SEPARATOR, LOAD_RESOURCE, MISPLACED_MARKER_CODE, MISSING_NAME_CODE, MODEL_RESOURCE,
    MODEL_ROOT, MODEL_ROOT_PREFIX, NAME_KIND, NODE_KIND_KIND, PATH_KIND, PATH_ROOT_CODE,
    PATH_ROOT_ERROR, PATH_SELECTOR_CODE, PATH_SEPARATOR, PATTERN_CHARACTERS, PLANNER_DEFAULT_CODE,
    RUN_SELECTOR_KINDS, SEED_RESOURCE, SELECTABLE_NODE_KINDS, SOURCE_RESOURCE, SQL_FILE_SUFFIX,
    SUGGESTION_CUTOFF, SUGGESTION_LIMIT, TABLE_FUNCTION_RESOURCE, TAG_KIND, TEST_KIND,
    UDF_RESOURCE, UNIT_TEST_CODE, UNIT_TEST_ONLY_TEST_AND_BUILD, UNKNOWN_KIND_CODE,
    UNKNOWN_NAME_CODE, UNKNOWN_PATH_CODE, UNKNOWN_TAG_CODE, UNMAPPED_KIND_CODE, UNMAPPED_KINDS,
};
use crate::graph::errors::SelectorError;
use crate::graph::models::{
    BuildResources, EdgeDirection as Direction, ParsedSelector, ProjectGraph,
};
use sqlbuild_core::graph_walk::main::breadth_first_reach::breadth_first_reach;
use sqlbuild_core::text::main::close_matches::close_matches;
use sqlbuild_core::text::main::glob_match::glob_match;

pub(crate) type Keys = BTreeSet<ObjectKey>;
type Resolved = Result<Keys, SelectorError>;

pub(crate) fn error(code: &'static str, message: String) -> SelectorError {
    SelectorError {
        code,
        message,
        help: None,
    }
}

/// The nodes `select` less `exclude` selects, with the functions and seeds they need. A whole job's nodes already hold what the job builds, less what its own exclude leaves out, so they are not expanded again.
pub(crate) fn resolve(
    graph: &ProjectGraph,
    select: &[String],
    exclude: &[String],
) -> Result<Vec<ObjectKey>, SelectorError> {
    let all = || -> Keys { graph.names.iter().map(|(_, key)| key.clone()).collect() };
    if select.is_empty() && exclude.is_empty() {
        return Ok(all().into_iter().collect());
    }
    let (jobs, others): (Vec<String>, Vec<String>) = select
        .iter()
        .flat_map(|selector| selector.split_whitespace())
        .map(str::to_owned)
        .partition(|token| whole_job(graph, token));
    let selected: Keys = if select.is_empty() {
        all()
    } else {
        tokens(graph, &others)?
    };
    let excluded: Keys = tokens(graph, exclude)?;
    let scoped: Keys = selected.difference(&excluded).cloned().collect();
    let mut built: Keys = build_resources(graph, &scoped, BuildResources::SELECTION)
        .difference(&excluded)
        .cloned()
        .collect();
    built.extend(tokens(graph, &jobs)?.difference(&excluded).cloned());
    Ok(built.into_iter().collect())
}

/// Whether `token` selects whole jobs, a bare name counting only when it names no graph resource.
fn whole_job(graph: &ProjectGraph, token: &str) -> bool {
    !token.contains(INTERSECTION_SEPARATOR)
        && parse(token).is_ok_and(|parsed| {
            parsed.selects_whole_job(|name| {
                graph.key_named(name).is_none()
                    && graph
                        .jobs
                        .as_ref()
                        .is_some_and(|jobs| jobs.contains_key(name))
            })
        })
}

/// Python's `expand_required_build_resources`: the functions a selected scope calls, with the functions those call, and the seeds anywhere upstream of it.
pub(crate) fn build_resources(
    graph: &ProjectGraph,
    selected: &Keys,
    include: BuildResources,
) -> Keys {
    let mut expanded: Keys = selected.clone();
    if include.upstream_functions {
        let called = selected
            .iter()
            .flat_map(|key| graph.edges(key, Direction::Upstream))
            .filter(|upstream| is_function(upstream));
        let mut reached: HashSet<&ObjectKey> = called.clone().collect();
        let Ok(()) = breadth_first_reach(called, None, &mut reached, |current| {
            Ok::<_, Infallible>(
                graph
                    .edges(current, Direction::Upstream)
                    .iter()
                    .filter(|upstream| is_function(upstream)),
            )
        });
        expanded.extend(reached.into_iter().cloned());
    }
    if include.upstream_seeds {
        let mut reached: HashSet<&ObjectKey> = HashSet::new();
        let Ok(()) = breadth_first_reach(selected, None, &mut reached, |current| {
            Ok::<_, Infallible>(graph.edges(current, Direction::Upstream))
        });
        expanded.extend(
            reached
                .into_iter()
                .filter(|upstream| upstream.0 == SEED_RESOURCE)
                .cloned(),
        );
    }
    if include.downstream_functions {
        for key in selected.iter().filter(|key| key.0 == MODEL_RESOURCE) {
            expanded.extend(
                graph
                    .edges(key, Direction::Downstream)
                    .iter()
                    .filter(|key| is_function(key))
                    .cloned(),
            );
        }
    }
    expanded
}

pub(crate) fn is_function(key: &ObjectKey) -> bool {
    key.0 == UDF_RESOURCE || key.0 == TABLE_FUNCTION_RESOURCE
}

/// The union of whitespace-separated tokens across `selectors`, without build expansion.
pub(crate) fn tokens(graph: &ProjectGraph, selectors: &[String]) -> Resolved {
    let mut resolved: Keys = Keys::new();
    for selector in selectors {
        for token in selector
            .split(char::is_whitespace)
            .filter(|token| !token.is_empty())
        {
            resolved.extend(intersection(graph, token)?);
        }
    }
    Ok(resolved)
}

fn intersection(graph: &ProjectGraph, token: &str) -> Resolved {
    let mut parts = token.split(INTERSECTION_SEPARATOR);
    let mut result: Keys = single(graph, parts.next().unwrap_or_default())?;
    for part in parts {
        let next: Keys = single(graph, part)?;
        result = result.intersection(&next).cloned().collect();
    }
    Ok(result)
}

fn single(graph: &ProjectGraph, raw: &str) -> Resolved {
    match parse(raw)? {
        ParsedSelector::Path {
            start,
            end,
            upstream,
            downstream,
        } => path(graph, (&start, &end), (upstream, downstream)),
        ParsedSelector::Kind {
            kind,
            value,
            upstream,
            downstream,
        } => {
            let keys: Keys = matched(graph, &kind, &value)?;
            let mut result: Keys = keys.clone();
            for key in &keys {
                if upstream {
                    result.extend(graph.closure(key, Direction::Upstream));
                }
                if downstream {
                    result.extend(graph.closure(key, Direction::Downstream));
                }
            }
            Ok(result)
        }
    }
}

fn path(graph: &ProjectGraph, names: (&str, &str), expand: (bool, bool)) -> Resolved {
    let start: ObjectKey = named(graph, names.0)?;
    let end: ObjectKey = named(graph, names.1)?;
    let Some(mut result) = graph.path_nodes(&start, &end) else {
        return Err(error(
            PLANNER_DEFAULT_CODE,
            format!(
                "'{}:{}' is not downstream of '{}:{}'",
                end.0, end.1, start.0, start.1
            ),
        ));
    };
    if expand.0 {
        result.extend(graph.closure(&start, Direction::Upstream));
    }
    if expand.1 {
        result.extend(graph.closure(&end, Direction::Downstream));
    }
    Ok(result)
}

fn named(graph: &ProjectGraph, name: &str) -> Result<ObjectKey, SelectorError> {
    if let Some(key) = graph.key_named(name) {
        return Ok(key.clone());
    }
    let job: bool = name.starts_with(&format!("{JOB_KIND}{KIND_SEPARATOR}"))
        || name.starts_with(&format!("{JOB_GROUP_KIND}{KIND_SEPARATOR}"))
        || graph
            .jobs
            .as_ref()
            .is_some_and(|jobs| jobs.contains_key(name));
    Err(if job {
        error(
            PATH_SELECTOR_CODE,
            format!("path selector endpoint '{name}' is a job; path selectors join two nodes"),
        )
    } else {
        error(UNKNOWN_NAME_CODE, format!("unknown selector name '{name}'"))
    })
}

/// Whether a `job:` part or an unknown bare name in `selectors` needs jobs; paths never do.
pub(crate) fn needs_jobs(graph: &ProjectGraph, selectors: &[String], also_known: &[&str]) -> bool {
    selectors
        .iter()
        .flat_map(|selector| selector.split(char::is_whitespace))
        .flat_map(|token| token.split(INTERSECTION_SEPARATOR))
        .filter(|part| !part.is_empty())
        .any(|part| match parse(part) {
            Ok(ParsedSelector::Kind { kind, value, .. }) => {
                kind == JOB_KIND
                    || kind == JOB_GROUP_KIND
                    || kind == JOBPATH_KIND
                    || (kind == NAME_KIND
                        && !is_pattern(&value)
                        && graph.key_named(&value).is_none()
                        && !also_known.contains(&value.as_str()))
            }
            _ => false,
        })
}

pub(crate) fn parse(raw: &str) -> Result<ParsedSelector, SelectorError> {
    let stripped: &str = raw.trim_matches(char::is_whitespace);
    if stripped.is_empty() {
        return Err(error(EMPTY_SELECTOR_CODE, "empty selector".to_owned()));
    }
    let upstream: bool = stripped.starts_with(EXPANSION_MARKER);
    let downstream: bool = stripped.ends_with(EXPANSION_MARKER);
    let core: &str = stripped
        .trim_start_matches(EXPANSION_MARKER)
        .trim_end_matches(EXPANSION_MARKER);
    if core.is_empty() {
        return Err(error(
            MISSING_NAME_CODE,
            format!("selector '{stripped}' has no name after removing '+' markers"),
        ));
    }
    if core.contains(EXPANSION_MARKER) {
        return Err(error(
            MISPLACED_MARKER_CODE,
            format!("selector '{stripped}' contains '+' in an unsupported position"),
        ));
    }
    if let Some((start, end)) = core.split_once(PATH_SEPARATOR) {
        let (start, end) = (
            start.trim_matches(char::is_whitespace),
            end.trim_matches(char::is_whitespace),
        );
        if start.is_empty() || end.is_empty() {
            return Err(error(
                PATH_SELECTOR_CODE,
                format!("path selector '{stripped}' requires names on both sides of '~'"),
            ));
        }
        return Ok(ParsedSelector::Path {
            start: start.to_owned(),
            end: end.to_owned(),
            upstream,
            downstream,
        });
    }
    let (kind, value): (&str, &str) = match core.split_once(KIND_SEPARATOR) {
        Some((prefix, value)) => {
            if !is_selector_kind(prefix) {
                return Err(error(
                    UNKNOWN_KIND_CODE,
                    format!("unknown selector type '{prefix}' in '{stripped}'"),
                ));
            }
            if value.is_empty() {
                return Err(error(
                    EMPTY_VALUE_CODE,
                    format!("selector '{stripped}' has empty value after ':'"),
                ));
            }
            (prefix, value)
        }
        None if core.contains(FOLDER_SEPARATOR) => (PATH_KIND, core.trim_matches(FOLDER_SEPARATOR)),
        None => (NAME_KIND, core),
    };
    Ok(ParsedSelector::Kind {
        kind: kind.to_owned(),
        value: value.to_owned(),
        upstream,
        downstream,
    })
}

fn is_selector_kind(prefix: &str) -> bool {
    [
        SEED_RESOURCE,
        SOURCE_RESOURCE,
        LOAD_RESOURCE,
        TAG_KIND,
        PATH_KIND,
        TEST_KIND,
        JOB_KIND,
        JOB_GROUP_KIND,
        JOBPATH_KIND,
        NODE_KIND_KIND,
        AUDIT_KIND,
    ]
    .contains(&prefix)
        || RUN_SELECTOR_KINDS.contains(&prefix)
        || UNMAPPED_KINDS.contains(&prefix)
}

/// Python's `match_selector_keys`: the keys one parsed selector names before `+` expansion.
pub(crate) fn matched(graph: &ProjectGraph, kind: &str, value: &str) -> Resolved {
    match kind {
        TAG_KIND => {
            let keys: Keys = graph.tagged(value);
            if keys.is_empty() {
                return Err(error(
                    UNKNOWN_TAG_CODE,
                    format!("no models found with tag '{value}'"),
                ));
            }
            Ok(keys)
        }
        PATH_KIND => folder(graph, value),
        JOB_KIND => job(graph, value, false),
        JOB_GROUP_KIND => job(graph, value, true),
        JOBPATH_KIND => job_folder(graph, value),
        AUDIT_KIND => audit(graph, value),
        kind if RUN_SELECTOR_KINDS.contains(&kind) => run_results(graph, (kind, value)),
        NODE_KIND_KIND => of_kind(graph, value),
        TEST_KIND => Err(error(
            UNIT_TEST_CODE,
            format!(
                "selector '{TEST_KIND}{KIND_SEPARATOR}{value}' selects a unit test; \
                 {UNIT_TEST_ONLY_TEST_AND_BUILD}"
            ),
        )),
        _ => {
            let keys: Keys = lookup(graph, kind, value)?;
            if !keys.is_empty() {
                return Ok(keys);
            }
            let pattern: bool = is_pattern(value);
            let names: Vec<&str> = graph
                .names
                .iter()
                .map(|(name, _)| name.as_str())
                .chain(
                    graph
                        .jobs
                        .iter()
                        .flat_map(|jobs| jobs.keys().map(String::as_str)),
                )
                .collect();
            Err(SelectorError {
                code: UNKNOWN_NAME_CODE,
                message: format!(
                    "unknown selector {} '{value}'",
                    if pattern { "pattern" } else { "name" }
                ),
                help: (!pattern).then(|| suggestion(value, names)).flatten(),
            })
        }
    }
}

pub(crate) fn suggestion(value: &str, mut names: Vec<&str>) -> Option<String> {
    names.sort_unstable();
    let matches: Vec<String> = close_matches(value, &names, SUGGESTION_LIMIT, SUGGESTION_CUTOFF);
    if matches.is_empty() {
        return None;
    }
    let quoted: Vec<String> = matches.iter().map(|name| format!("'{name}'")).collect();
    Some(format!("did you mean {}?", quoted.join(", ")))
}

fn lookup(graph: &ProjectGraph, kind: &str, value: &str) -> Resolved {
    let resource: Option<&str> = match kind {
        NAME_KIND => None,
        SEED_RESOURCE | SOURCE_RESOURCE | LOAD_RESOURCE => Some(kind),
        _ => {
            return Err(error(
                UNMAPPED_KIND_CODE,
                format!("selector type '{kind}' does not map to a resource type yet"),
            ));
        }
    };
    let kind_matches = |key: &ObjectKey| resource.is_none_or(|resource| key.0 == resource);
    if !is_pattern(value) {
        if resource.is_none()
            && graph.key_named(value).is_none()
            && let Some(Some(keys)) = graph.jobs.as_ref().map(|jobs| jobs.get(value))
        {
            return keys.clone();
        }
        return Ok(graph
            .key_named(value)
            .filter(|key| kind_matches(key))
            .cloned()
            .into_iter()
            .collect());
    }
    Ok(graph
        .names
        .iter()
        .filter(|(name, key)| kind_matches(key) && glob_matches(value, name))
        .map(|(_, key)| key.clone())
        .collect())
}

/// The SQL resources of one node kind; Python node kinds need the Python node graph.
fn of_kind(graph: &ProjectGraph, value: &str) -> Resolved {
    if !SELECTABLE_NODE_KINDS.contains(&value) {
        return Err(unknown_node_kind(value));
    }
    if UNMAPPED_KINDS.contains(&value) {
        return Err(error(
            UNMAPPED_KIND_CODE,
            format!(
                "selector '{NODE_KIND_KIND}{KIND_SEPARATOR}{value}' selects Python nodes; \
                 they cannot be selected here"
            ),
        ));
    }
    let keys: Keys = graph
        .names
        .iter()
        .filter(|(_, key)| key.0 == value || (value == FUNCTION_KIND_ALIAS && is_function(key)))
        .map(|(_, key)| key.clone())
        .collect();
    if keys.is_empty() {
        return Err(error(
            PLANNER_DEFAULT_CODE,
            format!("no nodes found of kind '{value}'"),
        ));
    }
    Ok(keys)
}

/// `value` is not a node kind; suggest the closest ones.
pub(crate) fn unknown_node_kind(value: &str) -> SelectorError {
    SelectorError {
        code: UNKNOWN_NAME_CODE,
        message: format!("unknown node kind '{value}'"),
        help: suggestion(value, SELECTABLE_NODE_KINDS.to_vec()).or_else(|| {
            Some(format!(
                "node kinds are {}",
                SELECTABLE_NODE_KINDS.join(", ")
            ))
        }),
    }
}

/// The nodes the jobs, or with `groups` the job groups, `value` names or matches select.
fn job(graph: &ProjectGraph, value: &str, groups: bool) -> Resolved {
    let (kind, noun, other_kind, other_noun) = match groups {
        true => (JOB_GROUP_KIND, "job group", JOB_KIND, "job"),
        false => (JOB_KIND, "job", JOB_GROUP_KIND, "job group"),
    };
    let Some(jobs) = &graph.jobs else {
        return Err(error(
            UNMAPPED_KIND_CODE,
            format!(
                "selector '{kind}{KIND_SEPARATOR}{value}' selects a {noun}; {noun}s cannot be selected here"
            ),
        ));
    };
    let wanted = jobs
        .keys()
        .filter(|name| graph.job_groups.contains(*name) == groups);
    let names: Vec<&String> = match matching_names(value, wanted, noun) {
        Ok(names) => names,
        Err(_) if jobs.contains_key(value) => {
            return Err(SelectorError {
                code: UNKNOWN_NAME_CODE,
                message: format!(
                    "'{kind}{KIND_SEPARATOR}{value}' names a {other_noun}, and {kind}{KIND_SEPARATOR} selects {noun}s only"
                ),
                help: Some(format!(
                    "select it with '{other_kind}{KIND_SEPARATOR}{value}'"
                )),
            });
        }
        Err(unknown) => return Err(unknown),
    };
    let mut keys: Keys = Keys::new();
    for name in names {
        keys.extend(jobs[name].clone()?);
    }
    Ok(keys)
}

/// The nodes the jobs declared in folder `value` below [`JOBS_ROOT`], or in its subfolders, select.
fn job_folder(graph: &ProjectGraph, value: &str) -> Resolved {
    let selector: String = format!("{JOBPATH_KIND}{KIND_SEPARATOR}{value}");
    let Some(jobs) = &graph.jobs else {
        return Err(error(
            UNMAPPED_KIND_CODE,
            format!("selector '{selector}' selects jobs; jobs cannot be selected here"),
        ));
    };
    if graph.job_files.values().any(Option::is_none) {
        return Err(error(
            UNMAPPED_KIND_CODE,
            format!(
                "selector '{selector}' selects jobs by the folder they are declared in, \
                 and the files jobs are declared in aren't known here"
            ),
        ));
    }
    let folder: String = folder_name(value);
    let folders: Vec<(&String, String)> = graph
        .job_files
        .iter()
        .filter_map(|(name, file)| Some((name, job_folder_of(file.as_deref()?)?)))
        .collect();
    let mut keys: Keys = Keys::new();
    let mut matched: bool = false;
    for (name, declared) in &folders {
        if folder_holds(&folder, declared) {
            matched = true;
            if let Some(selected) = jobs.get(*name) {
                keys.extend(selected.clone()?);
            }
        }
    }
    if !matched {
        let mut known: BTreeSet<&str> = BTreeSet::new();
        for (_, declared) in &folders {
            let mut parent: &str = declared;
            while !parent.is_empty() {
                known.insert(parent);
                parent = parent.rsplit_once('/').map_or("", |(parent, _)| parent);
            }
        }
        return Err(SelectorError {
            code: UNKNOWN_PATH_CODE,
            message: format!("no jobs declared under '{JOBS_ROOT}/{folder}'"),
            help: suggestion(&folder, known.into_iter().collect()),
        });
    }
    Ok(keys)
}

/// The folder `jobpath:<value>` names, with `/` separators and no slash at either end; empty names every folder.
pub(crate) fn folder_name(value: &str) -> String {
    value.replace('\\', "/").trim_matches('/').to_owned()
}

/// Whether `folder`, as [`folder_name`] gives it, is `declared` or one of its parents.
pub(crate) fn folder_holds(folder: &str, declared: &str) -> bool {
    folder.is_empty() || declared == folder || declared.starts_with(&format!("{folder}/"))
}

/// The folder below [`JOBS_ROOT`] a job declared in `file` sits in, empty at its top; `None` for a file outside it, such as a job group's.
pub(crate) fn job_folder_of(file: &str) -> Option<String> {
    let file: String = file.replace('\\', "/");
    let below: &str = file.strip_prefix(JOBS_ROOT)?.strip_prefix('/')?;
    Some(
        below
            .rsplit_once('/')
            .map_or(String::new(), |(folder, _)| folder.to_owned()),
    )
}

/// The `names` that `value` names or, as a glob, matches; none is an unknown-`noun` error suggesting the closest name.
pub(crate) fn matching_names<'n>(
    value: &str,
    names: impl Iterator<Item = &'n String> + Clone,
    noun: &str,
) -> Result<Vec<&'n String>, SelectorError> {
    let pattern: bool = is_pattern(value);
    let matched: Vec<&String> = names
        .clone()
        .filter(|name| *name == value || (pattern && glob_matches(value, name)))
        .collect();
    if !matched.is_empty() {
        return Ok(matched);
    }
    Err(SelectorError {
        code: UNKNOWN_NAME_CODE,
        message: format!(
            "unknown {noun} {} '{value}'",
            if pattern { "pattern" } else { "name" }
        ),
        help: (!pattern)
            .then(|| suggestion(value, names.map(String::as_str).collect()))
            .flatten(),
    })
}

fn folder(graph: &ProjectGraph, value: &str) -> Resolved {
    let folder: String = value.replace('\\', "/").trim_matches('/').to_owned();
    let selector: &str = if folder == MODEL_ROOT {
        ""
    } else if let Some(rest) = folder.strip_prefix(MODEL_ROOT_PREFIX) {
        rest
    } else {
        return Err(error(PATH_ROOT_CODE, PATH_ROOT_ERROR.to_owned()));
    };
    let keys: Keys = graph
        .paths
        .iter()
        .filter(|(_, indexed)| {
            selector.is_empty()
                || indexed == selector
                || indexed.starts_with(&format!("{selector}/"))
        })
        .map(|(key, _)| key.clone())
        .collect();
    if keys.is_empty() {
        let hint: &str = if folder.ends_with(SQL_FILE_SUFFIX) {
            " Path selectors match folders; select a single model by its name."
        } else {
            ""
        };
        return Err(error(
            UNKNOWN_PATH_CODE,
            format!("no models found under path '{folder}'.{hint}"),
        ));
    }
    Ok(keys)
}

pub(crate) fn is_pattern(value: &str) -> bool {
    value.contains(PATTERN_CHARACTERS)
}

impl ProjectGraph {
    pub(crate) fn key_named(&self, name: &str) -> Option<&ObjectKey> {
        self.name_index
            .get(name)
            .map(|&position| &self.names[position].1)
    }

    fn tagged(&self, tag: &str) -> Keys {
        self.tags
            .iter()
            .find(|(name, _)| name == tag)
            .map(|(_, keys)| keys.iter().cloned().collect())
            .unwrap_or_default()
    }
}

/// Python's `fnmatch.fnmatchcase`: `*`, `?`, `[seq]` and `[!seq]` over characters.
pub(crate) fn glob_matches(pattern: &str, name: &str) -> bool {
    glob_match(name, pattern)
}
