//! Python's unified selector resolution across SQL resources and Python nodes.

use std::collections::{BTreeSet, HashMap, HashSet};

use dagnet_core::text::main::glob_match::glob_match;

use crate::assembly::project::types::ObjectKey;
use crate::definition_changes::constants::PYTHON_NODE_KINDS;
use crate::graph::main::build_resources::build_resources;
use crate::graph::main::reachable_graph_keys::reachable_graph_keys;
use crate::graph::main::resolve_selector_tokens::resolve_selector_tokens;
use crate::graph::models::{BuildResources, EdgeDirection};
use crate::python_selection::_helpers::nodes::{
    Names, error, folder_root, select_nodes, selector_folder, unit_test_error,
};
use crate::python_selection::_helpers::validation::{
    source_loaders, terminal_loaders, validate_boundaries, validate_selected_dependencies,
};
use crate::python_selection::constants::{
    ASSET_KIND, CHECK_KIND, EXPANSION_MARKER, INTERSECTION_SEPARATOR, JOB_KIND, LOAD_KIND,
    LOADER_KIND, NAME_KIND, NODE_KIND_KIND, PATH_KIND, PATH_ROOT_CODE, PATH_ROOT_ERROR,
    PLANNER_DEFAULT_CODE, SEED_KIND, SINK_KIND, SOURCE_KIND, SOURCE_RESOURCE, SQL_MODEL_PATH_ROOT,
    TAG_KIND, TEST_KIND, UNKNOWN_NAME_CODE, UNKNOWN_TAG_CODE,
};
use crate::python_selection::models::{Atom, PythonSelectionNode, RunSelection, SelectionContext};
use dagnet_selector_syntax::selector::constants::{AUDIT_KIND, RUN_SELECTOR_KINDS};
use dagnet_selector_syntax::selector::constants::{JOB_GROUP_KIND, JOBPATH_KIND};
use dagnet_selector_syntax::selector::errors::SelectorError;
use dagnet_selector_syntax::selector::main::parse_selector::parse_selector;
use dagnet_selector_syntax::selector::models::ParsedSelector;
use sqlbuild_core::constants::PYTHON_NODE_ROOT as PYTHON_NODE_PATH_ROOT;

type Atoms = BTreeSet<Atom>;
type Resolved = Result<Atoms, SelectorError>;

fn python_atoms(names: Names) -> Atoms {
    names.into_iter().map(Atom::Python).collect()
}

fn sql_atoms(keys: impl IntoIterator<Item = ObjectKey>) -> Atoms {
    keys.into_iter().map(Atom::Sql).collect()
}

fn sql_keys(atoms: &Atoms) -> Vec<ObjectKey> {
    atoms
        .iter()
        .filter_map(|atom| match atom {
            Atom::Sql(key) => Some(key.clone()),
            Atom::Python(_) => None,
        })
        .collect()
}

/// Python's `resolve_python_sql_run_selectors`. A whole job's nodes already hold what the job builds, less what its own exclude leaves out, so they are not expanded again.
pub(crate) fn run_selection(
    context: &SelectionContext<'_>,
    select: &[String],
    exclude: &[String],
) -> Result<RunSelection, SelectorError> {
    validate_boundaries(context)?;
    let (jobs, others): (Vec<String>, Vec<String>) = select
        .iter()
        .flat_map(|group| group.split_whitespace())
        .map(str::to_owned)
        .partition(|token| selects_jobs(context, token));
    let mut selected: Atoms = if select.is_empty() {
        let mut every: Atoms =
            sql_atoms(context.sql.graph.names.iter().map(|(_, key)| key.clone()));
        every.extend(
            context
                .nodes
                .by_name
                .keys()
                .map(|name| Atom::Python((*name).to_owned())),
        );
        every
    } else {
        groups(context, &others)?
    };
    let excluded: Atoms = excluded(context, exclude)?;
    selected = selected.difference(&excluded).cloned().collect();
    let required: Atoms = sql_atoms(build_resources(
        context.sql.graph,
        &sql_keys(&selected),
        BuildResources::SELECTION,
    ));
    selected.extend(required.difference(&excluded).cloned());
    selected.extend(groups(context, &jobs)?.difference(&excluded).cloned());
    let is_check =
        |atom: &Atom| matches!(atom, Atom::Python(name) if context.nodes.is_kind(name, CHECK_KIND));
    let checks: Vec<&str> = selected
        .iter()
        .filter(|atom| is_check(atom))
        .filter_map(|atom| match atom {
            Atom::Python(name) => Some(name.as_str()),
            Atom::Sql(_) => None,
        })
        .collect();
    if !select.is_empty()
        && let Some(message) = unselected_checked_nodes(context, &selected, &checks)
    {
        return Err(error(PLANNER_DEFAULT_CODE, message));
    }
    let runnable: Atoms = selected
        .into_iter()
        .filter(|atom| !is_check(atom))
        .collect();
    validate_selected_dependencies(context, &runnable)?;
    Ok(selection(context, sql_keys(&runnable), &runnable))
}

/// The first matched check a build cannot run after the nodes it checks, as an error message.
fn unselected_checked_nodes(
    context: &SelectionContext<'_>,
    selected: &Atoms,
    checks: &[&str],
) -> Option<String> {
    let loaded: HashSet<&str> = source_loaders(context.sql)
        .into_iter()
        .map(|(source, _)| source)
        .collect();
    for check in checks {
        if let Some(message) = unrunnable_check(context, selected, &loaded, check) {
            return Some(message);
        }
    }
    None
}

/// Why a build cannot run `check`: it checks a source no loader writes, or an unselected node.
fn unrunnable_check(
    context: &SelectionContext<'_>,
    selected: &Atoms,
    loaded: &HashSet<&str>,
    check: &str,
) -> Option<String> {
    let sql: &[ObjectKey] = context
        .nodes
        .node(check)
        .map_or(&[][..], |node| &node.sql_deps);
    let unloaded: Vec<String> = sql
        .iter()
        .filter(|(kind, name)| kind == SOURCE_RESOURCE && !loaded.contains(name.as_str()))
        .map(|(kind, name)| format!("{kind}:{name}"))
        .collect();
    if !unloaded.is_empty() {
        return Some(format!(
            "Python check '{check}' checks {}, which a build does not load, so the check \
             would not run; run it with sqb check, or narrow the selector so it no longer \
             matches the check.",
            unloaded.join(", ")
        ));
    }
    let missing: Vec<String> = context
        .nodes
        .edges(check, EdgeDirection::Upstream)
        .iter()
        .filter(|name| !selected.contains(&Atom::Python((*name).clone())))
        .filter_map(|name| Some(format!("{}:{name}", context.nodes.node(name)?.kind)))
        .chain(
            sql.iter()
                .filter(|key| !selected.contains(&Atom::Sql((*key).clone())))
                .map(|(kind, name)| format!("{kind}:{name}")),
        )
        .collect();
    (!missing.is_empty()).then(|| {
        format!(
            "Python check '{check}' checks {}, which the selection does not include; \
             select it too, or narrow the selector so it no longer matches the check.",
            missing.join(", ")
        )
    })
}

/// The SQL keys and Python node names selected; a loader and the source it writes are one load, selected together.
fn selection(context: &SelectionContext<'_>, sql: Vec<ObjectKey>, atoms: &Atoms) -> RunSelection {
    let terminal: HashMap<&str, &str> = terminal_loaders(context.sql);
    let mut keys: BTreeSet<ObjectKey> = sql.into_iter().collect();
    let mut names: Vec<String> = Vec::new();
    for atom in atoms {
        let Atom::Python(name) = atom else {
            continue;
        };
        if context.nodes.is_kind(name, LOADER_KIND) {
            let source: &str = terminal.get(name.as_str()).copied().unwrap_or(name);
            keys.insert((SOURCE_RESOURCE.to_owned(), source.to_owned()));
        }
        names.push(name.clone());
    }
    let mut loaders: Vec<(&str, &str)> = terminal.iter().map(|(l, s)| (*l, *s)).collect();
    loaders.sort_unstable();
    for (loader, source) in loaders {
        let key: ObjectKey = (SOURCE_RESOURCE.to_owned(), source.to_owned());
        if keys.contains(&key)
            && context.nodes.is_kind(loader, LOADER_KIND)
            && !names.iter().any(|name| name == loader)
        {
            names.push(loader.to_owned());
        }
    }
    RunSelection {
        sql_keys: keys.into_iter().collect(),
        python_node_names: names,
    }
}

/// The SQL keys with their build functions and the Python node names, checks included, that selectors name; nothing is refused.
pub(crate) fn node_selection(
    context: &SelectionContext<'_>,
    select: &[String],
    exclude: &[String],
) -> Result<RunSelection, SelectorError> {
    validate_boundaries(context)?;
    let excluded: Atoms = excluded(context, exclude)?;
    let selected: Atoms = groups(context, select)?
        .difference(&excluded)
        .cloned()
        .collect();
    let sql: Vec<ObjectKey> = build_resources(
        context.sql.graph,
        &sql_keys(&selected),
        BuildResources::SELECTION,
    )
    .into_iter()
    .filter(|key| !excluded.contains(&Atom::Sql(key.clone())))
    .collect();
    Ok(selection(context, sql, &selected))
}

/// [`node_selection`] without the functions it builds with or its project validation, for a selection already validated.
pub(crate) fn named_selection(
    context: &SelectionContext<'_>,
    select: &[String],
    exclude: &[String],
) -> Result<RunSelection, SelectorError> {
    let selected: Atoms = named_atoms(context, select, exclude)?;
    Ok(selection(context, sql_keys(&selected), &selected))
}

/// The atoms `select` names, less those `exclude` names.
fn named_atoms(context: &SelectionContext<'_>, select: &[String], exclude: &[String]) -> Resolved {
    Ok(groups(context, select)?
        .difference(&excluded(context, exclude)?)
        .cloned()
        .collect())
}

/// The excluded atoms with the sinks of each excluded model and the managed loader of each excluded source, which runs only as that source.
fn excluded(context: &SelectionContext<'_>, exclude: &[String]) -> Resolved {
    let mut atoms: Atoms = groups(context, exclude)?;
    let sinks: Atoms = sql_atoms(build_resources(
        context.sql.graph,
        &sql_keys(&atoms),
        BuildResources::EXCLUSION,
    ));
    atoms.extend(sinks);
    let loaders: Vec<Atom> = source_loaders(context.sql)
        .into_iter()
        .filter(|(source, _)| {
            atoms.contains(&Atom::Sql((
                SOURCE_RESOURCE.to_owned(),
                (*source).to_owned(),
            )))
        })
        .map(|(_, loader)| Atom::Python(loader.to_owned()))
        .collect();
    atoms.extend(loaders);
    Ok(atoms)
}

fn groups(context: &SelectionContext<'_>, raw_groups: &[String]) -> Resolved {
    let mut resolved: Atoms = Atoms::new();
    for group in raw_groups {
        for token in group.split_whitespace() {
            resolved.extend(intersection(context, token)?);
        }
    }
    Ok(resolved)
}

fn intersection(context: &SelectionContext<'_>, token: &str) -> Resolved {
    let parts: Vec<Atoms> = token
        .split(INTERSECTION_SEPARATOR)
        .map(|part| single(context, part))
        .collect::<Result<_, _>>()?;
    let mut parts = parts.into_iter();
    let mut result: Atoms = parts.next().unwrap_or_default();
    for part in parts {
        result = result.intersection(&part).cloned().collect();
    }
    Ok(result)
}

fn single(context: &SelectionContext<'_>, raw: &str) -> Resolved {
    let (upstream, downstream) = match parse_selector(raw)? {
        ParsedSelector::Path { .. } => return single_side(context, raw),
        ParsedSelector::Kind {
            upstream,
            downstream,
            ..
        } => (upstream, downstream),
    };
    if !upstream && !downstream {
        return single_side(context, raw);
    }
    let core: &str = raw
        .trim()
        .trim_start_matches(EXPANSION_MARKER)
        .trim_end_matches(EXPANSION_MARKER);
    let mut atoms: Atoms = Atoms::new();
    if upstream {
        let resolved: Atoms = single_side(context, &format!("{EXPANSION_MARKER}{core}"))?;
        let dependencies: Atoms = sql_dependency_upstream(context, &resolved);
        atoms.extend(resolved);
        atoms.extend(dependencies);
    }
    if downstream {
        let resolved: Atoms = single_side(context, &format!("{core}{EXPANSION_MARKER}"))?;
        atoms.extend(downstream_closure(context, resolved));
    }
    Ok(atoms)
}

/// The SQL resources selected Python nodes declare, with their SQL upstream and loaders.
fn sql_dependency_upstream(context: &SelectionContext<'_>, atoms: &Atoms) -> Atoms {
    let starts: Vec<ObjectKey> = atoms
        .iter()
        .filter_map(|atom| match atom {
            Atom::Python(name) => context.nodes.node(name),
            Atom::Sql(_) => None,
        })
        .flat_map(|node| node.sql_deps.iter().cloned())
        .collect();
    let selected: Atoms = sql_atoms(reachable_graph_keys(
        &starts,
        context.sql.graph,
        EdgeDirection::Upstream,
    ));
    let loaders: Atoms = terminal_loader_atoms(context, &selected);
    selected.into_iter().chain(loaders).collect()
}

fn declares_any(node: &PythonSelectionNode, keys: &HashSet<&ObjectKey>) -> bool {
    node.sql_deps.iter().any(|key| keys.contains(key))
}

/// `atoms` with everything downstream across both graphs: the source each terminal loader fills and its SQL downstream, and the Python nodes reading any of it.
fn downstream_closure(context: &SelectionContext<'_>, mut atoms: Atoms) -> Atoms {
    loop {
        let before: usize = atoms.len();
        let filled: Atoms = filled_source_downstream(context, &atoms);
        atoms.extend(filled);
        let dependents: Atoms = sql_dependent_python(context, &atoms);
        atoms.extend(dependents);
        let loads: Atoms = python_dependent_loads(context, &atoms);
        atoms.extend(loads);
        if atoms.len() == before {
            return atoms;
        }
    }
}

/// The sources the selected terminal loaders fill, with every SQL resource downstream of them.
fn filled_source_downstream(context: &SelectionContext<'_>, atoms: &Atoms) -> Atoms {
    let terminal: HashMap<&str, &str> = terminal_loaders(context.sql);
    let starts: Vec<ObjectKey> = atoms
        .iter()
        .filter_map(|atom| match atom {
            Atom::Python(name) => terminal.get(name.as_str()),
            Atom::Sql(_) => None,
        })
        .map(|source| (SOURCE_RESOURCE.to_owned(), (*source).to_owned()))
        .collect();
    sql_atoms(reachable_graph_keys(
        &starts,
        context.sql.graph,
        EdgeDirection::Downstream,
    ))
}

/// The loads whose `depends_on` names a selected Python node, with every SQL resource downstream of them.
fn python_dependent_loads(context: &SelectionContext<'_>, atoms: &Atoms) -> Atoms {
    let starts: Vec<ObjectKey> = context
        .sql
        .loads
        .iter()
        .filter(|(_, deps)| names_selected_python(deps, atoms))
        .map(|(load, _)| (LOAD_KIND.to_owned(), load.clone()))
        .collect();
    sql_atoms(reachable_graph_keys(
        &starts,
        context.sql.graph,
        EdgeDirection::Downstream,
    ))
}

/// Whether any of a load's Python `deps` is a selected Python node.
fn names_selected_python(deps: &[String], atoms: &Atoms) -> bool {
    deps.iter()
        .any(|dep| atoms.contains(&Atom::Python(dep.clone())))
}

/// Runnable Python nodes declaring a selected SQL resource, with their downstream nodes.
fn sql_dependent_python(context: &SelectionContext<'_>, atoms: &Atoms) -> Atoms {
    let selected: HashSet<&ObjectKey> = atoms
        .iter()
        .filter_map(|atom| match atom {
            Atom::Sql(key) => Some(key),
            Atom::Python(_) => None,
        })
        .collect();
    let dependents: BTreeSet<&str> = context
        .nodes
        .graph
        .nodes
        .iter()
        .filter(|node| node.kind != CHECK_KIND)
        .filter(|node| declares_any(node, &selected))
        .map(|node| node.name.as_str())
        .collect();
    if dependents.is_empty() {
        return Atoms::new();
    }
    let mut names: Names = context
        .nodes
        .closure(dependents.iter().copied(), EdgeDirection::Downstream);
    names.extend(dependents.iter().map(|name| (*name).to_owned()));
    python_atoms(
        names
            .into_iter()
            .filter(|name| !context.nodes.is_kind(name, CHECK_KIND))
            .collect(),
    )
}

fn single_side(context: &SelectionContext<'_>, raw: &str) -> Resolved {
    let (kind, value, upstream) = match parse_selector(raw)? {
        ParsedSelector::Path { upstream, .. } => {
            return Ok(with_loaders(context, resolve_sql(context, raw)?, upstream));
        }
        ParsedSelector::Kind {
            kind,
            value,
            upstream,
            ..
        } => (kind, value, upstream),
    };
    let atoms: Atoms = match kind.as_str() {
        TEST_KIND => return Err(unit_test_error(raw)),
        PATH_KIND => resolve_path(context, raw, &value)?,
        SEED_KIND | SOURCE_KIND | LOAD_KIND | SINK_KIND => resolve_sql(context, raw)?,
        JOB_KIND | JOB_GROUP_KIND | JOBPATH_KIND => resolve_job(context, raw)?,
        kind if RUN_SELECTOR_KINDS.contains(&kind) => resolve_job(context, raw)?,
        AUDIT_KIND => resolve_sql(context, raw)?,
        ASSET_KIND | LOADER_KIND | CHECK_KIND => {
            return resolve_typed(context, raw, (&kind, &value));
        }
        TAG_KIND => resolve_tag(context, raw, &value)?,
        NODE_KIND_KIND if [ASSET_KIND, LOADER_KIND, CHECK_KIND].contains(&value.as_str()) => {
            resolve_python(context, raw)?
        }
        NODE_KIND_KIND => resolve_sql(context, raw)?,
        NAME_KIND => resolve_name(context, raw, &value)?,
        _ => {
            return Err(error(
                PLANNER_DEFAULT_CODE,
                format!("unsupported selector '{raw}'"),
            ));
        }
    };
    Ok(with_loaders(context, atoms, upstream))
}

fn with_loaders(context: &SelectionContext<'_>, atoms: Atoms, upstream: bool) -> Atoms {
    if !upstream {
        return atoms;
    }
    let loaders: Atoms = terminal_loader_atoms(context, &atoms);
    atoms.into_iter().chain(loaders).collect()
}

/// The SQL keys one selector matches, without the functions and seeds they need: a selection adds those once its exclude applies, so an exclude or intersection names exactly what it matches.
fn resolve_sql(context: &SelectionContext<'_>, raw: &str) -> Resolved {
    Ok(sql_atoms(resolve_selector_tokens(
        context.sql.graph,
        &[raw.to_owned()],
    )?))
}

/// A job's or past run's SQL keys and Python nodes, with `+` also expanding them over the Python node graph.
fn resolve_job(context: &SelectionContext<'_>, raw: &str) -> Resolved {
    let ParsedSelector::Kind {
        upstream,
        downstream,
        ..
    } = parse_selector(raw)?
    else {
        return resolve_sql(context, raw);
    };
    let mut atoms: Atoms = Atoms::new();
    let mut members: Vec<String> = Vec::new();
    for atom in resolve_sql(context, raw)? {
        match atom {
            Atom::Sql((kind, name))
                if PYTHON_NODE_KINDS.contains(&kind.as_str())
                    && context.nodes.node(&name).is_some() =>
            {
                members.push(name);
            }
            atom => {
                atoms.insert(atom);
            }
        }
    }
    let mut names: Names = members.iter().cloned().collect();
    for (expand, direction) in [
        (upstream, EdgeDirection::Upstream),
        (downstream, EdgeDirection::Downstream),
    ] {
        if expand {
            names.extend(
                context
                    .nodes
                    .closure(members.iter().map(String::as_str), direction),
            );
        }
    }
    atoms.extend(python_atoms(names));
    Ok(atoms)
}

fn resolve_python(context: &SelectionContext<'_>, raw: &str) -> Resolved {
    Ok(python_atoms(select_nodes(
        &context.nodes,
        &[raw.to_owned()],
        &[],
    )?))
}

fn resolve_typed(
    context: &SelectionContext<'_>,
    raw: &str,
    (kind, value): (&str, &str),
) -> Resolved {
    if kind == LOADER_KIND {
        let terminal: HashMap<&str, &str> = terminal_loaders(context.sql);
        let matched: Option<&&str> = terminal.keys().filter(|name| glob_match(name, value)).min();
        if let Some(&loader) = matched {
            return Err(error(
                UNKNOWN_NAME_CODE,
                format!(
                    "loader selector '{value}' matches managed source loader '{loader}'; \
                     select it as source:{}",
                    terminal[loader]
                ),
            ));
        }
    }
    resolve_python(context, raw)
}

fn resolve_tag(context: &SelectionContext<'_>, raw: &str, tag: &str) -> Resolved {
    let mut atoms: Atoms = Atoms::new();
    for resolved in [resolve_sql(context, raw), resolve_python(context, raw)] {
        match resolved {
            Ok(found) => atoms.extend(found),
            Err(failure) if failure.code == UNKNOWN_TAG_CODE => {}
            Err(failure) => return Err(failure),
        }
    }
    if atoms.is_empty() {
        return Err(error(
            PLANNER_DEFAULT_CODE,
            format!("no SQL resources or Python nodes found with tag '{tag}'"),
        ));
    }
    Ok(atoms)
}

fn resolve_path(context: &SelectionContext<'_>, raw: &str, value: &str) -> Resolved {
    let folder: String = selector_folder(value);
    match folder_root(&folder) {
        SQL_MODEL_PATH_ROOT => resolve_sql(context, raw),
        PYTHON_NODE_PATH_ROOT => resolve_python(context, raw),
        _ => Err(error(PATH_ROOT_CODE, PATH_ROOT_ERROR.to_owned())),
    }
}

fn both_error(name: &str) -> SelectorError {
    error(
        PLANNER_DEFAULT_CODE,
        format!(
            "selector name '{name}' matches both a SQL resource and a Python node; \
             resource names must be globally unique"
        ),
    )
}

/// Whether `token` selects whole jobs, a bare name counting only when it names no SQL resource or Python node.
fn selects_jobs(context: &SelectionContext<'_>, token: &str) -> bool {
    !token.contains(INTERSECTION_SEPARATOR)
        && parse_selector(token).is_ok_and(|parsed| {
            parsed.selects_whole_job(|name| {
                is_job(context, name)
                    && !context.sql_names.contains_key(name)
                    && context.nodes.named(name).is_empty()
            })
        })
}

fn is_job(context: &SelectionContext<'_>, value: &str) -> bool {
    context
        .sql
        .graph
        .jobs
        .as_ref()
        .is_some_and(|jobs| jobs.contains_key(value))
}

fn unknown_name(value: &str) -> SelectorError {
    error(
        UNKNOWN_NAME_CODE,
        format!("unknown selector name '{value}'"),
    )
}

fn resolve_name(context: &SelectionContext<'_>, raw: &str, value: &str) -> Resolved {
    let terminal: HashMap<&str, &str> = terminal_loaders(context.sql);
    if !context.nodes.is_pattern(value) {
        let sql: bool = context.sql_names.contains_key(value);
        let python: bool = !context.nodes.named(value).is_empty();
        return match (sql, python) {
            (true, _) if terminal.contains_key(value) => resolve_sql(context, raw),
            (true, true) => Err(both_error(value)),
            (true, false) => resolve_sql(context, raw),
            (false, true) => resolve_python(context, raw),
            (false, false) if is_job(context, value) => resolve_job(context, raw),
            (false, false) => Err(unknown_name(value)),
        };
    }
    let sql_names: BTreeSet<&str> = context
        .sql
        .graph
        .names
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| glob_match(name, value))
        .collect();
    let python_names: BTreeSet<&str> = context
        .nodes
        .by_name
        .keys()
        .copied()
        .filter(|name| glob_match(name, value))
        .collect();
    if let Some(conflict) = sql_names
        .intersection(&python_names)
        .find(|name| !terminal.contains_key(*name))
    {
        return Err(both_error(conflict));
    }
    let mut atoms: Atoms = Atoms::new();
    if !sql_names.is_empty() {
        atoms.extend(resolve_sql(context, raw)?);
    }
    if !python_names.is_empty() {
        let duplicates: HashSet<&str> = sql_names
            .iter()
            .copied()
            .filter(|name| terminal.contains_key(name))
            .collect();
        atoms.extend(resolve_python(context, raw)?.into_iter().filter(
            |atom| !matches!(atom, Atom::Python(name) if duplicates.contains(name.as_str())),
        ));
    }
    if atoms.is_empty() {
        return Err(unknown_name(value));
    }
    Ok(atoms)
}

/// Python's `_required_terminal_loader_atoms`: loaders of selected sources and the Python selected loads depend on, with their upstream.
fn terminal_loader_atoms(context: &SelectionContext<'_>, atoms: &Atoms) -> Atoms {
    let loaders: HashMap<&str, &str> = source_loaders(context.sql).into_iter().collect();
    let mut required: Atoms = Atoms::new();
    for atom in atoms {
        let Atom::Sql((resource, source)) = atom else {
            continue;
        };
        if resource == LOAD_KIND {
            let deps = context
                .sql
                .loads
                .iter()
                .filter(|(load, _)| load == source)
                .flat_map(|(_, deps)| deps.iter().map(String::as_str))
                .filter(|dep| context.nodes.node(dep).is_some());
            for dep in deps {
                required.insert(Atom::Python(dep.to_owned()));
                required.extend(python_atoms(
                    context.nodes.closure([dep], EdgeDirection::Upstream),
                ));
            }
            continue;
        }
        if resource != SOURCE_RESOURCE {
            continue;
        }
        let Some(&loader) = loaders.get(source.as_str()) else {
            continue;
        };
        if context.nodes.node(loader).is_none() {
            continue;
        }
        required.insert(Atom::Python(loader.to_owned()));
        required.extend(python_atoms(
            context.nodes.closure([loader], EdgeDirection::Upstream),
        ));
    }
    required
}
