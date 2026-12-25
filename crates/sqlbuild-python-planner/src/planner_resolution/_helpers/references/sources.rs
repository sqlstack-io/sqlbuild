//! Source contract validation and adapter-controlled projection rendering.

use crate::planner_resolution::_helpers::references::values::cursor_wrap;
use crate::planner_resolution::_helpers::references::values::filtering_of;
use crate::planner_resolution::_helpers::references::values::method;
use crate::planner_resolution::_helpers::references::values::string;
use crate::planner_resolution::models::ContractViolation;
use crate::planner_resolution::models::CursorFiltering;
use crate::planner_strategy::main::values::input_error::input_error;
use dagnet_python::bindings::models::KeywordArguments;
use pyo3::IntoPyObject;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::{PyDict, PyTuple};
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::native_host::models::Dialect;
use sqlbuild_python_base::native_host::types::Syntax;
use sqlbuild_python_base::records::main::construct::error_class::error_class;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::mapping_get::mapping_get;
use sqlbuild_python_base::records::types::ErrorId;
use sqlbuild_python_base::type_system::main::types_equal::types_equal;
use sqlbuild_python_project::references::main::render_source_read::render_source_read;
use sqlbuild_sqltext::resolution::main::column_name_key::column_name_key;
use sqlbuild_sqltext::resolution::main::{
    reference_spans::reference_spans, source_alias::source_alias,
};
use sqlbuild_sqltext::sql_scan::main::bounded_expansions::bounded_expansions;
use sqlbuild_sqltext::sql_scan::main::dialect_lexical_syntax::dialect_lexical_syntax;
use sqlbuild_sqltext::sql_scan::main::expansion_followed_by::expansion_followed_by;
use sqlbuild_sqltext::sql_scan::models::LexicalSyntax;

fn source_error(py: Python<'_>, message: &str, code: &str, help: Option<&str>) -> PyErr {
    let Some(help) = help else {
        return input_error(py, ErrorId::PlannerInput, message, Some(code));
    };
    let fields = [
        ("message", string(py, message)),
        ("code", string(py, code)),
        ("help", string(py, help)),
    ];
    match error_class(py, ErrorId::PlannerInput).and_then(|class| call_with(&class, &fields)) {
        Ok(error) => PyErr::from_value(error),
        Err(error) => error,
    }
}

fn rows(value: &Bound<'_, PyAny>) -> PyResult<Vec<(String, Option<String>)>> {
    value
        .try_iter()?
        .map(|row| {
            let row = row?;
            Ok((
                native_field(&row, "name")?.extract()?,
                native_field(&row, "type")?.extract()?,
            ))
        })
        .collect()
}

fn violation_error(py: Python<'_>, violation: &ContractViolation) -> PyErr {
    source_error(py, &violation.message, violation.code, violation.help)
}

fn column_violation(
    entry: &Bound<'_, PyAny>,
    columns: &Bound<'_, PyAny>,
    dialect: &Bound<'_, Dialect>,
    relation: &str,
) -> PyResult<Option<ContractViolation>> {
    let help = if native_field(entry, "expression")?.is_none() {
        "restore the columns in the warehouse, or remove them from the source's declared columns"
    } else {
        "return the columns from the source expression, or remove them from the source's declared columns"
    };
    let declared = rows(&native_field(entry, "columns")?)?;
    let available = rows(columns)?;
    let available: std::collections::HashMap<String, Option<String>> = available
        .into_iter()
        .map(|(name, kind)| (column_name_key(&name), kind))
        .collect();
    let missing = declared
        .iter()
        .filter(|(name, _)| !available.contains_key(&column_name_key(name)))
        .map(|(name, _)| name.as_str())
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        return Ok(Some(ContractViolation {
            message: format!(
                "source {relation} declares columns not found in warehouse: {}",
                missing.join(", ")
            ),
            code: "S401",
            help: Some(help),
        }));
    }
    if native_field(entry, "contract")?
        .extract::<Option<String>>()?
        .as_deref()
        != Some("enforced")
    {
        return Ok(None);
    }
    for (name, kind) in declared {
        let Some(kind) = kind else {
            continue;
        };
        let Some(Some(actual)) = available.get(&column_name_key(&name)) else {
            continue;
        };
        if actual.is_empty() {
            continue;
        }
        let equal: bool =
            types_equal(&dialect.syntax("sql_analysis_dialect_name")?, actual, &kind)?;
        if !equal {
            return Ok(Some(ContractViolation {
                message: format!(
                    "source {relation} column '{name}' has type {actual} but contract declares {kind}"
                ),
                code: "S404",
                help: None,
            }));
        }
    }
    Ok(None)
}

/// The `S401` or `S404` a source's live warehouse columns break its declared columns with, if any.
fn contract_violation(
    (entry, columns): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    dialect: &Bound<'_, Dialect>,
    (name, relation): (&str, &str),
) -> PyResult<Option<ContractViolation>> {
    let expression = !native_field(entry, "expression")?.is_none();
    let enforced = native_field(entry, "contract")?
        .extract::<Option<String>>()?
        .as_deref()
        == Some("enforced");
    if !columns.is_truthy()? || (expression && !enforced) {
        return Ok(None);
    }
    let label = if expression {
        format!("source expression '{name}'")
    } else {
        relation.to_owned()
    };
    column_violation(entry, columns, dialect, &label)
}

/// Each enforced source with warehouse columns it does not declare, and its `S406` warning.
pub(crate) fn enforced_undeclared_columns(
    (source_map, warehouse_columns): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    dialect: &Bound<'_, Dialect>,
) -> PyResult<Vec<(String, ContractViolation)>> {
    let mut warnings: Vec<(String, ContractViolation)> = Vec::new();
    for name in source_map.try_iter()? {
        let name: String = name?.extract()?;
        let entry = mapping_get(source_map, name.as_str())?;
        let columns = mapping_get(warehouse_columns, name.as_str())?;
        if entry.is_none()
            || !columns.is_truthy()?
            || native_field(&entry, "contract")?
                .extract::<Option<String>>()?
                .as_deref()
                != Some("enforced")
        {
            continue;
        }
        let declared: std::collections::HashSet<String> = rows(&native_field(&entry, "columns")?)?
            .iter()
            .map(|(column, _)| column_name_key(column))
            .collect();
        let undeclared: Vec<String> = rows(&columns)?
            .into_iter()
            .map(|(column, _)| column)
            .filter(|column| !declared.contains(&column_name_key(column)))
            .collect();
        if undeclared.is_empty() {
            continue;
        }
        let label = if native_field(&entry, "expression")?.is_none() {
            render_source_read_relation(dialect, &entry)?
        } else {
            format!("source expression '{name}'")
        };
        let plural = if undeclared.len() == 1 { "" } else { "s" };
        let message = format!(
            "source {label} has {} undeclared column{plural}: {}",
            undeclared.len(),
            undeclared.join(", ")
        );
        warnings.push((
            name,
            ContractViolation {
                message,
                code: "S406",
                help: Some(
                    "declare the columns in the source, for example with \
                     `sqb contract generate --from <target> --write`",
                ),
            },
        ));
    }
    Ok(warnings)
}

/// Each named source whose live warehouse columns break its declared columns, with the violation.
pub(crate) fn source_contract_violations(
    (source_map, warehouse_columns): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    dialect: &Bound<'_, Dialect>,
    names: &std::collections::BTreeSet<String>,
) -> PyResult<Vec<(String, ContractViolation)>> {
    let mut violations: Vec<(String, ContractViolation)> = Vec::new();
    for name in names {
        let entry = mapping_get(source_map, name.as_str())?;
        if entry.is_none() {
            continue;
        }
        let relation = render_source_read_relation(dialect, &entry)?;
        let columns = mapping_get(warehouse_columns, name.as_str())?;
        if let Some(violation) = contract_violation((&entry, &columns), dialect, (name, &relation))?
        {
            violations.push((name.clone(), violation));
        }
    }
    Ok(violations)
}

fn cast_projection<'py>(
    dialect: &Bound<'py, Dialect>,
    (name, source_type): (&str, Option<&str>),
    declared: &str,
    kind: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let py = dialect.py();
    method(
        dialect,
        "render_source_expression_cast",
        &[
            (
                "expression",
                dialect.syntax("render_identifier")?.call1((name,))?,
            ),
            ("target_type", string(py, kind)),
            (
                "alias",
                dialect.syntax("render_identifier")?.call1((declared,))?,
            ),
            ("source_type", source_type.into_pyobject(py)?.into_any()),
        ],
    )
}

fn cast_source(
    entry: &Bound<'_, PyAny>,
    columns: &Bound<'_, PyAny>,
    dialect: &Bound<'_, Dialect>,
    relation: String,
) -> PyResult<String> {
    let declared = rows(&native_field(entry, "columns")?)?;
    if !declared.iter().any(|(_, kind)| kind.is_some()) {
        return Ok(relation);
    }
    let py = entry.py();
    let expression = !native_field(entry, "expression")?.is_none();
    let source_name: String = native_field(entry, "name")?.extract()?;
    if columns.is_none() {
        if expression {
            return Err(source_error(
                py,
                &format!(
                    "source expression '{source_name}' type enforcement requires query output column metadata"
                ),
                "S402",
                None,
            ));
        }
        return Ok(relation);
    }
    let available = rows(columns)?;
    let plan = sqlbuild_sqltext::resolution::main::source_cast_plan::source_cast_plan(
        &declared, &available, expression,
    );
    let names: Vec<&str> = available.iter().map(|(name, _)| name.as_str()).collect();
    let source_types: std::collections::HashMap<String, Option<&str>> = available
        .iter()
        .map(|(name, kind)| (column_name_key(name), kind.as_deref()))
        .collect();
    let source_type = |name: &str| source_types.get(&column_name_key(name)).copied().flatten();
    if expression {
        let name_map: std::collections::HashMap<String, &str> = names
            .iter()
            .map(|name| (column_name_key(name), *name))
            .collect();
        let missing = declared
            .iter()
            .filter(|(name, _)| !name_map.contains_key(&column_name_key(name)))
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>();
        if !missing.is_empty() {
            let available = if names.is_empty() {
                "<none>".to_owned()
            } else {
                names.join(", ")
            };
            return Err(source_error(
                py,
                &format!(
                    "source expression '{source_name}' declares columns not found in query output: {}. Available query output columns: {available}",
                    missing.join(", ")
                ),
                "S403",
                None,
            ));
        }
        let mut projections: Vec<Bound<'_, PyAny>> = Vec::new();
        for projection in &plan.projections {
            projections.push(if let Some((declared, kind)) = &projection.cast {
                cast_projection(
                    dialect,
                    (&projection.name, source_type(&projection.name)),
                    declared,
                    kind,
                )?
            } else {
                dialect
                    .syntax("render_identifier")?
                    .call1((&projection.name,))?
            });
        }
        return method(
            dialect,
            "render_source_expression_cast_subquery",
            &[
                ("source_relation", string(py, &relation)),
                ("projections", PyTuple::new(py, projections)?.into_any()),
            ],
        )?
        .extract();
    }
    if plan.projections.is_empty() {
        return Ok(relation);
    }
    let mut projections: Vec<Bound<'_, PyAny>> = Vec::new();
    for projection in &plan.projections {
        if let Some((name, kind)) = &projection.cast {
            projections.push(cast_projection(
                dialect,
                (&projection.name, source_type(&projection.name)),
                name,
                kind,
            )?);
        }
    }
    method(
        dialect,
        "_render_source_relation_cast_subquery_with_columns",
        &[
            ("source_relation", string(py, &relation)),
            (
                "cast_projections",
                PyTuple::new(py, projections)?.into_any(),
            ),
            (
                "cast_column_names",
                PyTuple::new(
                    py,
                    plan.projections.iter().map(|projection| &projection.name),
                )?
                .into_any(),
            ),
            (
                "warehouse_column_names",
                PyTuple::new(py, names)?.into_any(),
            ),
            (
                "all_columns_cast",
                plan.all_columns_cast
                    .into_pyobject(py)?
                    .to_owned()
                    .into_any(),
            ),
        ],
    )?
    .extract()
}

#[pyfunction]
#[pyo3(signature = (*, dialect, source_entry))]
pub(crate) fn render_source_read_relation(
    dialect: &Bound<'_, Dialect>,
    source_entry: &Bound<'_, PyAny>,
) -> PyResult<String> {
    render_source_read(source_entry, dialect)
}

fn resolve_one(
    (source_map, warehouse_columns): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    dialect: &Bound<'_, Dialect>,
    filtering: &CursorFiltering<'_>,
    (name, original): (&str, &str),
) -> PyResult<String> {
    let entry = mapping_get(source_map, name)?;
    if entry.is_none() {
        return Ok(original.to_owned());
    }
    let dialect = dialect.clone();
    let mut relation = render_source_read_relation(&dialect, &entry)?;
    let columns = mapping_get(warehouse_columns, name)?;
    if let Some(violation) = contract_violation((&entry, &columns), &dialect, (name, &relation))? {
        return Err(violation_error(entry.py(), &violation));
    }
    if native_field(&entry, "type_enforcement")?.is_truthy()? {
        relation = cast_source(&entry, &columns, &dialect, relation)?;
    }
    cursor_wrap(&dialect, filtering, relation, (name, false))
}

#[pyfunction]
#[pyo3(signature = (**kwargs))]
pub(crate) fn resolve_source_references(
    py: Python<'_>,
    kwargs: Option<Bound<'_, PyDict>>,
) -> PyResult<String> {
    let args = KeywordArguments::read(
        py,
        "resolve_source_references",
        kwargs,
        (
            &[
                "query_sql",
                "source_map",
                "source_warehouse_columns",
                "star_exclude_keyword",
                "cursor_bounds",
                "cursor_filter_inputs",
                "dialect",
                "cursor_type",
                "lower_bound_inclusive",
            ],
            &[],
        ),
    )?;
    resolve_sources(
        &args.value("query_sql")?.extract::<String>()?,
        (
            &args.value("source_map")?,
            &args.value("source_warehouse_columns")?,
        ),
        &Dialect::passed(args.value("dialect")?)?,
        &filtering_of(&args)?,
    )
}

/// `__source` references replaced with their read relations, cursor inputs filtered; `lookups` holds the source map and warehouse columns.
pub(crate) fn resolve_sources(
    sql: &str,
    lookups: (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    dialect: &Bound<'_, Dialect>,
    filtering: &CursorFiltering<'_>,
) -> PyResult<String> {
    let aliases = dialect
        .syntax("requires_derived_table_aliases")?
        .call0()?
        .is_truthy()?;
    let mut output = String::new();
    let mut last = 0;
    let spans = reference_spans(sql, "source");
    if spans.is_empty() {
        return Ok(sql.to_owned());
    }
    let dialect_name: Option<String> = dialect.syntax("sql_analysis_dialect_name")?.extract()?;
    let syntax: LexicalSyntax = dialect_lexical_syntax(dialect_name.as_deref().unwrap_or_default());
    let mut relations: Vec<(usize, usize, String)> = Vec::with_capacity(spans.len());
    for span in spans {
        let mut relation = resolve_one(
            lookups,
            dialect,
            filtering,
            (&span.name, &sql[span.start..span.end]),
        )?;
        let mut end = span.end;
        if aliases && relation.trim_start().starts_with('(') {
            let (aliased_end, alias) = source_alias(sql, span.end, &span.name);
            let clause = format!(" AS {alias}");
            relation = expansion_followed_by(&relation, &clause, Some(&syntax));
            relation.push_str(&clause);
            end = aliased_end;
        }
        relations.push((span.start, end, relation));
    }
    let sites: Vec<(usize, usize, &str)> = relations
        .iter()
        .map(|(start, end, relation)| (*start, *end, relation.as_str()))
        .collect();
    let bounded = bounded_expansions(sql, &sites, Some(&syntax));
    for expansion in bounded {
        relations[expansion.index].2 = expansion.text;
    }
    for (start, end, relation) in &relations {
        output.push_str(sql.get(last..*start).unwrap_or_default());
        output.push_str(relation);
        last = *end;
    }
    output.push_str(&sql[last..]);
    Ok(output)
}
