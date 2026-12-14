//! Build scenario relation locations through adapter callbacks, and their local tables.

use crate::planner_scenario::_helpers::values::error;
use crate::planner_scenario::constants::DBT_REF;
use crate::planner_scenario::constants::LOCAL_TABLE_PREFIX;
use crate::planner_scenario::constants::MODEL;
use crate::planner_scenario::constants::REF;
use crate::planner_scenario::constants::SCENARIO_PLAN_INTERNAL;
use crate::planner_scenario::constants::SCENARIO_PLAN_MISSING_RELATION_TARGET;
use crate::planner_scenario::constants::SEED;
use crate::planner_scenario::constants::SOURCE;
use crate::planner_scenario::models::ScenarioRelations;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python, pyfunction};
use pyo3::types::{PyDict, PyDictMethods, PyString};
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::replaced_keywords::replaced_keywords;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_project::resource_views::main::source_reads::source_entry::source_entry;

#[pyfunction(name = "build_scenario_relation_plan")]
#[pyo3(signature = (**kwargs))]
pub(crate) fn build_scenario_relation_plan_of<'py>(
    py: Python<'py>,
    kwargs: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let args = KeywordArguments::read(
        py,
        "build_scenario_relation_plan",
        kwargs,
        (
            &[
                "project",
                "graph_plan",
                "relation_map",
                "render_qualified_name",
            ],
            &["database", "schema"],
        ),
    )?;
    build_scenario_relation_plan(&ScenarioRelations {
        project: args.value("project")?,
        graph_plan: args.value("graph_plan")?,
        relation_map: args.value("relation_map")?,
        render_qualified_name: args.value("render_qualified_name")?,
        database: args.value("database")?,
        schema: args.value("schema")?,
    })
}

/// The scenario's model, seed, source and fixture locations under its relation map.
pub(crate) fn build_scenario_relation_plan<'py>(
    args: &ScenarioRelations<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = args.project.py();
    let graph = &args.graph_plan;
    let artifacts = PyDict::new(py);
    for artifact in native_field(&args.relation_map, "artifacts")?.try_iter()? {
        let artifact = artifact?;
        let identity = native_field(&artifact, "identity")?;
        artifacts.set_item(
            (
                native_field(&identity, "kind")?,
                native_field(&identity, "logical_name")?,
            ),
            native_field(&artifact, "physical_name")?,
        )?;
    }
    let sources = PyDict::new(py);
    for source in
        sqlbuild_python_project::compiled_views::main::project::sources::sources(&args.project)?
            .try_iter()?
    {
        let source = source?;
        sources.set_item(
            sqlbuild_python_project::resource_views::main::source_reads::name::name(&source)?,
            source_entry(&source)?,
        )?;
    }
    let models = PyDict::new(py);
    let refs = PyDict::new(py);
    let source_fixtures = PyDict::new(py);
    let dbt_refs = PyDict::new(py);
    let seeds = PyDict::new(py);
    let seed_fixtures = PyDict::new(py);
    let source_map = PyDict::new(py);
    for (field, kind, locations) in [
        ("model_names", "model", &models),
        ("ref_fixture_names", "ref", &refs),
        ("source_fixture_names", "source", &source_fixtures),
        ("dbt_ref_fixture_names", "dbt_ref", &dbt_refs),
        ("seed_names", "seed", &seeds),
    ] {
        for name in native_field(graph, field)?.try_iter()? {
            let name: String = name?.extract()?;
            let target = target_for_artifact(args, &artifacts, kind, &name)?;
            locations.set_item(&name, &target)?;
            if kind == REF {
                models.set_item(&name, &target)?;
            } else if kind == SOURCE {
                let entry = sources
                    .get_item(&name)?
                    .ok_or_else(|| pyo3::exceptions::PyKeyError::new_err(name.clone()))?;
                let changes = PyDict::new(py);
                for field in ["database", "schema"] {
                    changes.set_item(field, native_field(&target, field)?)?;
                }
                changes.set_item("table", native_field(&target, "name")?)?;
                changes.set_item("expression", py.None())?;
                changes.set_item("type_enforcement", false)?;
                let replacement = replaced_keywords(&entry, &changes)?;
                source_map.set_item(&name, replacement)?;
            }
        }
    }
    for name in native_field(graph, "seed_fixture_names")?.try_iter()? {
        let name: String = name?.extract()?;
        let Some(target) = seeds.get_item(&name)? else {
            return Err(error(
                py,
                &format!("Scenario relation plan is missing seed target '{name}'"),
                SCENARIO_PLAN_MISSING_RELATION_TARGET,
                Some("This is likely a SQLBuild bug. Please file an issue with the scenario name."),
            )?);
        };
        seed_fixtures.set_item(name, target)?;
    }
    new_record_with(
        py,
        RecordId::ScenarioRelationPlan,
        &[
            ("scenario_name", native_field(graph, "name")?),
            ("relation_map", args.relation_map.clone()),
            ("model_locations", models.into_any()),
            ("seed_locations", seeds.into_any()),
            ("project_source_map", sources.into_any()),
            ("source_map", source_map.into_any()),
            ("source_fixture_locations", source_fixtures.into_any()),
            ("ref_fixture_locations", refs.into_any()),
            ("dbt_ref_fixture_locations", dbt_refs.into_any()),
            ("seed_fixture_locations", seed_fixtures.into_any()),
        ],
    )
}

fn target_for_artifact<'py>(
    args: &ScenarioRelations<'py>,
    artifacts: &Bound<'py, PyDict>,
    kind: &str,
    name: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let py = artifacts.py();
    let Some(physical) = artifacts.get_item((kind, name))? else {
        return Err(error(
            py,
            &format!("Scenario relation map is missing {kind} artifact '{name}'"),
            SCENARIO_PLAN_INTERNAL,
            Some("This is likely a SQLBuild bug. Please file an issue with the scenario name."),
        )?);
    };
    let database = args.database.clone();
    let schema = args.schema.clone();
    let qualified = call_with(
        &args.render_qualified_name,
        &[
            ("database", database.clone()),
            ("schema", schema.clone()),
            ("name", physical.clone()),
        ],
    )?;
    new_record_with(
        py,
        RecordId::CompiledRelationLocation,
        &[
            ("database", database),
            ("schema", schema),
            ("name", physical.clone()),
            (
                "qualified_name",
                if qualified.is_none() {
                    physical
                } else {
                    qualified
                },
            ),
        ],
    )
}

/// The logical names of a scenario's relations, by kind.
struct Names {
    sources: Vec<String>,
    refs: Vec<String>,
    dbt_refs: Vec<String>,
    seed_fixtures: Vec<String>,
    seeds: Vec<String>,
    models: Vec<String>,
}

/// The DuckDB table a local scenario run creates for one fixture or builds for one model.
#[pyfunction(name = "local_scenario_table_name")]
#[pyo3(signature = (*, kind, logical_name))]
pub(crate) fn local_scenario_table_name(kind: &str, logical_name: &str) -> String {
    format!("{LOCAL_TABLE_PREFIX}{kind}__{logical_name}")
}

/// The scenario's relation plan over local tables, and its SQL's planned names mapped to them.
#[pyfunction(name = "build_local_scenario_relations")]
pub(crate) fn build_local_scenario_relations<'py>(
    scenario_plan: &Bound<'py, PyAny>,
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyDict>)> {
    let graph = native_field(scenario_plan, "graph_plan")?;
    let plan = native_field(scenario_plan, "relation_plan")?;
    let entries: Vec<Bound<'py, PyAny>> = native_field(scenario_plan, "seed_entries")?
        .try_iter()?
        .collect::<PyResult<_>>()?;
    let listed = |field: &str| -> PyResult<Vec<String>> {
        native_field(&graph, field)?
            .try_iter()?
            .map(|name| name?.extract())
            .collect()
    };
    let names = Names {
        sources: listed("source_fixture_names")?,
        refs: listed("ref_fixture_names")?,
        dbt_refs: listed("dbt_ref_fixture_names")?,
        seed_fixtures: listed("seed_fixture_names")?,
        seeds: entries
            .iter()
            .map(|entry| native_field(entry, "name")?.extract())
            .collect::<PyResult<_>>()?,
        models: listed("model_names")?,
    };
    Ok((
        local_relation_plan(&plan, &names)?,
        relation_replacements(&plan, &entries, &names)?,
    ))
}

/// `plan` with every fixture, seed and model at its local table, and fixture sources read there.
fn local_relation_plan<'py>(
    plan: &Bound<'py, PyAny>,
    names: &Names,
) -> PyResult<Bound<'py, PyAny>> {
    let py = plan.py();
    let sources = local_locations(py, SOURCE, &names.sources)?;
    let refs = local_locations(py, REF, &names.refs)?;
    let seed_fixtures = local_locations(py, SEED, &names.seed_fixtures)?;
    let models = local_locations(py, MODEL, &names.models)?;
    models.update(refs.as_mapping())?;
    let seeds = local_locations(py, SEED, &names.seeds)?;
    seeds.update(seed_fixtures.as_mapping())?;
    let source_map = PyDict::new(py);
    source_map.update(
        native_field(plan, "source_map")?
            .cast::<PyDict>()?
            .as_mapping(),
    )?;
    for name in &names.sources {
        let entry = source_map
            .get_item(name)?
            .ok_or_else(|| pyo3::exceptions::PyKeyError::new_err(name.clone()))?;
        let changes = PyDict::new(py);
        for field in ["database", "schema", "table"] {
            changes.set_item(field, py.None())?;
        }
        changes.set_item("expression", local_scenario_table_name(SOURCE, name))?;
        changes.set_item("type_enforcement", false)?;
        source_map.set_item(name, replaced_keywords(&entry, &changes)?)?;
    }
    let changes = PyDict::new(py);
    changes.set_item("model_locations", models)?;
    changes.set_item("seed_locations", seeds)?;
    changes.set_item("source_map", source_map)?;
    changes.set_item("source_fixture_locations", sources)?;
    changes.set_item("ref_fixture_locations", refs)?;
    changes.set_item(
        "dbt_ref_fixture_locations",
        local_locations(py, DBT_REF, &names.dbt_refs)?,
    )?;
    changes.set_item("seed_fixture_locations", seed_fixtures)?;
    replaced_keywords(plan, &changes)
}

/// Each spelling of a planned relation the SQL may use, mapped to its local table.
fn relation_replacements<'py>(
    plan: &Bound<'py, PyAny>,
    entries: &[Bound<'py, PyAny>],
    names: &Names,
) -> PyResult<Bound<'py, PyDict>> {
    let py = plan.py();
    let seed_locations = native_field(plan, "seed_locations")?.cast_into::<PyDict>()?;
    let planned_seeds = PyDict::new(py);
    for entry in entries {
        let name = native_field(entry, "name")?;
        let target = match seed_locations.get_item(&name)? {
            Some(target) => target,
            None => native_field(entry, "destination")?,
        };
        planned_seeds.set_item(name, target)?;
    }
    let planned_models = PyDict::new(py);
    for (name, target) in native_field(plan, "model_locations")?
        .cast::<PyDict>()?
        .iter()
    {
        if !names.refs.contains(&name.extract::<String>()?) {
            planned_models.set_item(name, target)?;
        }
    }
    let seed_names: Vec<String> = [names.seed_fixtures.clone(), names.seeds.clone()].concat();
    let replacements = PyDict::new(py);
    for (kind, targets, known) in [
        (
            SOURCE,
            native_field(plan, "source_fixture_locations")?,
            &names.sources,
        ),
        (
            REF,
            native_field(plan, "ref_fixture_locations")?,
            &names.refs,
        ),
        (
            DBT_REF,
            native_field(plan, "dbt_ref_fixture_locations")?,
            &names.dbt_refs,
        ),
        (
            SEED,
            native_field(plan, "seed_fixture_locations")?,
            &seed_names,
        ),
        (SEED, planned_seeds.into_any(), &seed_names),
        (MODEL, planned_models.into_any(), &names.models),
    ] {
        for (name, target) in targets.cast::<PyDict>()?.iter() {
            let name: String = name.extract()?;
            if known.contains(&name) {
                let local = local_scenario_table_name(kind, &name);
                for spelling in spellings(&target)? {
                    replacements.set_item(spelling, &local)?;
                }
            }
        }
    }
    Ok(replacements)
}

/// The names, bare and quoted, that the SQL may spell `target` with.
fn spellings(target: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    let name: String = native_field(target, "name")?.extract()?;
    let part = |field: &str| -> PyResult<Option<String>> { native_field(target, field)?.extract() };
    let mut values: Vec<String> = vec![name.clone(), format!("\"{name}\"")];
    if let Some(qualified) = part("qualified_name")? {
        values.push(qualified.clone());
        values.push(format!("\"{qualified}\""));
    }
    if let Some(schema) = part("schema")? {
        values.push(format!("{schema}.{name}"));
        values.push(format!("\"{schema}\".\"{name}\""));
        if let Some(database) = part("database")? {
            values.push(format!("{database}.{schema}.{name}"));
            values.push(format!("\"{database}\".\"{schema}\".\"{name}\""));
        }
    }
    Ok(values)
}

/// Each of `names` at its local table of `kind`.
fn local_locations<'py>(
    py: Python<'py>,
    kind: &str,
    names: &[String],
) -> PyResult<Bound<'py, PyDict>> {
    let locations = PyDict::new(py);
    for name in names {
        let table = local_scenario_table_name(kind, name);
        let none = || py.None().into_bound(py);
        let target = new_record_with(
            py,
            RecordId::CompiledRelationLocation,
            &[
                ("database", none()),
                ("schema", none()),
                ("name", PyString::new(py, &table).into_any()),
                ("qualified_name", none()),
            ],
        )?;
        locations.set_item(name, target)?;
    }
    Ok(locations)
}
