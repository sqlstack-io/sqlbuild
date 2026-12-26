//! Bounded catalog pages use adapter inspection; build work relations are listed without their columns, as are relations whose columns can't be read.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};

use pyo3::IntoPyObjectExt;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods, PyFrozenSet, PyTuple};
use sqlbuild_analysis::work_relations::main::is_work_relation_name::is_work_relation_name;
use sqlbuild_orchestration::warehouse_metadata::constants::MAX_HISTORY_PAGE_RECORDS;
use sqlbuild_orchestration::warehouse_metadata::models::{
    CatalogRead, WarehouseCatalogColumn, WarehouseCatalogRecord, WarehouseHistoryPage,
    WarehouseHistoryRecord,
};

use crate::boundary::main::call_with::call_with;
use crate::records::main::fields::field::field;

pub(crate) fn read_catalog(
    py: Python<'_>,
    (adapter, connection): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    request: &CatalogRead,
) -> PyResult<WarehouseHistoryPage> {
    let limit = request.limit.unwrap_or(MAX_HISTORY_PAGE_RECORDS);
    if request.observed_since.is_some() {
        return Err(PyValueError::new_err(
            "catalog observations require full scans, not timestamp watermarks",
        ));
    }
    if limit == 0 || limit > MAX_HISTORY_PAGE_RECORDS {
        return Err(PyValueError::new_err(
            "metadata page limit is outside the supported bounds",
        ));
    }
    let namespace = [
        (
            "database",
            request.location.database.clone().into_bound_py_any(py)?,
        ),
        (
            "schema",
            request.location.schema.clone().into_bound_py_any(py)?,
        ),
    ];
    if !call_with(
        &adapter.getattr("lists_relations_authoritatively")?,
        &namespace,
    )?
    .extract::<bool>()?
    {
        return Err(PyValueError::new_err(
            "catalog listing is not authoritative for this namespace; scan incomplete",
        ));
    }
    let schema_scoped = adapter.is_instance(
        &py.import("sqlbuild.adapter.relations.types")?
            .getattr("SchemaScopedMetadataReader")?,
    )?;
    let mut selected: Vec<Selected<'_>> = Vec::new();
    let listed = if schema_scoped {
        field(
            &call_with(
                &adapter.getattr("read_schema_relation_listing")?,
                &[
                    ("connection", connection.clone()),
                    namespace[0].clone(),
                    namespace[1].clone(),
                ],
            )?,
            "entries",
        )?
    } else {
        call_with(
            &adapter.getattr("list_relations")?,
            &[
                ("connection", connection.clone()),
                namespace[0].clone(),
                (
                    "schemas",
                    (request.location.schema.clone(),).into_bound_py_any(py)?,
                ),
            ],
        )?
    };
    let mut relations: Vec<(String, Bound<'_, PyAny>, Bound<'_, PyAny>)> = Vec::new();
    for item in listed.try_iter()? {
        let item = item?;
        let (relation, key) = if schema_scoped {
            (field(&item, "relation")?, field(&item, "stored_name")?)
        } else {
            (item.clone(), field(&item, "name")?)
        };
        let name: String = field(&relation, "name")?.extract()?;
        relations.push((name, relation, key));
    }
    let listed_names: HashSet<String> = relations
        .iter()
        .map(|(name, _, _)| name.to_lowercase())
        .collect();
    for (name, relation, key) in relations {
        if request
            .after
            .as_ref()
            .and_then(|cursor| cursor[0].as_deref())
            .is_none_or(|after| name.as_str() > after)
        {
            let relation_type: String = field(&relation, "relation_type")?.extract()?;
            selected.push(((name, relation_type), key, relation));
        }
    }
    selected.sort_by(|left, right| left.0.0.cmp(&right.0.0));
    let more = selected.len() > limit;
    selected.truncate(limit);
    let next_after = if more {
        selected
            .last()
            .map(|((name, _), ..)| vec![Some(name.clone())])
    } else {
        None
    };
    let (work_relations, selected): (Vec<_>, Vec<_>) = selected
        .into_iter()
        .partition(|((name, _), ..)| is_work_relation_name(name, &listed_names));
    let ages: HashMap<String, RelationAges> = relation_ages((adapter, connection), &selected)?;
    let record = |name: String, relation_type: String, (columns, work_relation)| {
        let (created_at, last_altered_at) = ages.get(&name).copied().unwrap_or_default();
        WarehouseHistoryRecord::Catalog(WarehouseCatalogRecord {
            state_database: request.location.database.clone(),
            state_schema: request.location.schema.clone(),
            name,
            relation_type,
            columns,
            work_relation,
            created_at,
            last_altered_at,
            still_ours: None,
        })
    };
    let mut records: Vec<WarehouseHistoryRecord> = Vec::new();
    let mut work_names: Vec<String> = Vec::new();
    for ((name, relation_type), ..) in work_relations {
        work_names.push(name.clone());
        records.push(record(name, relation_type, (None, true)));
    }
    if selected.is_empty() {
        return Ok(WarehouseHistoryPage {
            records,
            next_after,
            change_token: None,
            unchanged: false,
            skipped_relations: Vec::new(),
            work_relations: work_names,
        });
    }
    let keys = selected.iter().map(|(_, key, _)| key);
    let columns = if schema_scoped {
        field(
            &call_with(
                &adapter.getattr("read_schema_column_listing")?,
                &[
                    ("connection", connection.clone()),
                    namespace[0].clone(),
                    namespace[1].clone(),
                    ("stored_names", PyFrozenSet::new(py, keys)?.into_any()),
                ],
            )?,
            "columns_by_stored_name",
        )?
    } else {
        call_with(
            &adapter.getattr("get_all_columns")?,
            &[
                ("connection", connection.clone()),
                namespace[0].clone(),
                (
                    "schemas",
                    (request.location.schema.clone(),).into_bound_py_any(py)?,
                ),
                ("names", PyTuple::new(py, keys)?.into_any()),
            ],
        )?
    };
    let columns = columns.cast::<PyDict>()?;
    let mut skipped_relations: Vec<String> = Vec::new();
    for ((name, relation_type), key, _) in selected {
        let Some(relation_columns) = columns.get_item(key)? else {
            skipped_relations.push(name.clone());
            records.push(record(name, relation_type, (None, false)));
            continue;
        };
        let mut decoded: Vec<WarehouseCatalogColumn> = Vec::new();
        for column in relation_columns.try_iter()? {
            let column = column?;
            decoded.push(WarehouseCatalogColumn {
                name: field(&column, "name")?.extract()?,
                data_type: field(&column, "type")?.extract()?,
            });
        }
        records.push(record(name, relation_type, (Some(decoded), false)));
    }
    Ok(WarehouseHistoryPage {
        records,
        next_after,
        change_token: None,
        unchanged: false,
        skipped_relations,
        work_relations: work_names,
    })
}

/// A listed relation's name and type, its catalog key, and the relation itself.
type Selected<'py> = ((String, String), Bound<'py, PyAny>, Bound<'py, PyAny>);

/// A relation's creation and last alteration times, each `None` when the warehouse doesn't say.
type RelationAges = (Option<DateTime<Utc>>, Option<DateTime<Utc>>);

/// The page's relation ages by name, when the adapter syncs them; empty otherwise.
fn relation_ages(
    (adapter, connection): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    selected: &[Selected<'_>],
) -> PyResult<HashMap<String, RelationAges>> {
    let py: Python<'_> = adapter.py();
    if selected.is_empty() || !adapter.call_method0("syncs_relation_ages")?.is_truthy()? {
        return Ok(HashMap::new());
    }
    let relations = PyTuple::new(py, selected.iter().map(|(.., relation)| relation))?;
    let aged = call_with(
        &adapter.getattr("with_relation_age_metadata")?,
        &[
            ("connection", connection.clone()),
            ("relations", relations.into_any()),
        ],
    )?;
    let mut ages: HashMap<String, RelationAges> = HashMap::new();
    for relation in aged.try_iter()? {
        let relation = relation?;
        ages.insert(
            field(&relation, "name")?.extract()?,
            (
                utc(&field(&relation, "created_at")?)?,
                utc(&field(&relation, "last_altered_at")?)?,
            ),
        );
    }
    Ok(ages)
}

/// A Python datetime as UTC, reading a naive one as UTC; `None` for `None`.
fn utc(value: &Bound<'_, PyAny>) -> PyResult<Option<DateTime<Utc>>> {
    if value.is_none() {
        return Ok(None);
    }
    let aware = if value.getattr("tzinfo")?.is_none() {
        let utc_zone = PyDict::new(value.py());
        utc_zone.set_item("tzinfo", value.py().import("datetime")?.getattr("UTC")?)?;
        value.call_method("replace", (), Some(&utc_zone))?
    } else {
        value.clone()
    };
    let text: String = aware.call_method0("isoformat")?.extract()?;
    DateTime::parse_from_rfc3339(&text)
        .map(|at| Some(at.with_timezone(&Utc)))
        .map_err(|error| PyValueError::new_err(format!("invalid relation age {text}: {error}")))
}
