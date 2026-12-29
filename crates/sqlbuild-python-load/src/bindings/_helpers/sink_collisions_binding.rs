//! `sqlload_sink_collisions`: the sinks whose destinations resolve, through their connections, to one table.

use std::collections::BTreeMap;

use pyo3::prelude::{Bound, PyResult, pyfunction};
use pyo3::types::PyDict;
use sqlbuild_load::model_sinks::main::one_destination::one_destination;
use sqlbuild_load::model_sinks::main::place_label::place_label;
use sqlload::adapters::session::models::SessionConnection;
use sqlload::loader::models::{DestinationPlace, ResolvedDestination};

use crate::bindings::_helpers::run_binding::session_connections;
use crate::runs::main::connected_places::connected_places;
use crate::sessions::main::join_session_closes::join_session_closes;
use crate::sessions::models::SessionCloses;

/// One sink as Python passes it: its name and connection key, SQLLoad project and sessions.
type SinkFromPython<'py> = ((String, Option<String>), String, Bound<'py, PyDict>);

/// One sink's table as the model names it, and the table its warehouse shows it plans.
type SpelledTable = (String, String);

/// Two sinks and the first's destination; with both sinks' tables when they plan different tables that a load's source spelling would match to one, whichever delivers first.
type SinkCollision = (
    (String, String),
    String,
    Option<(SpelledTable, SpelledTable)>,
);

/// One sink's name and connection key, SQLLoad project and session connections.
type SinkRequest = (
    (String, Option<String>),
    String,
    BTreeMap<String, SessionConnection>,
);

/// Each pair of `sinks` (each its name and the key its places' connection is compared under, such as a DuckDB file's path, else its connection's name; its SQLLoad project; its sessions) whose tables load into one destination once their connections resolve them, or could whichever loads first, as a load moves into an existing table its source spelling matches (`DailyOrders` into `dailyorders`), as `((first, second), destination, spelled tables)` in `sinks`' order, with the GIL released while it connects; a sink whose project can't connect is left to fail when it delivers. Every sink of a build delivers on its one target, so places alone are compared, as compile compares one target's sinks.
#[pyfunction]
#[pyo3(signature = (*, sinks))]
pub(crate) fn sqlload_sink_collisions(
    sinks: Vec<SinkFromPython<'_>>,
) -> PyResult<Vec<SinkCollision>> {
    let Some((_, _, first)) = sinks.first() else {
        return Ok(Vec::new());
    };
    let py = first.py();
    let closes = SessionCloses::default();
    let mut requests: Vec<SinkRequest> = Vec::new();
    for (sink, project, sessions) in &sinks {
        requests.push((
            sink.clone(),
            project.clone(),
            session_connections(sessions, &closes)?,
        ));
    }
    Ok(py.detach(move || {
        let mut placed: Vec<(String, ResolvedDestination)> = Vec::new();
        for ((name, key), project, sessions) in requests {
            let Ok(found) = connected_places(&project, sessions) else {
                continue;
            };
            placed.extend(found.into_iter().map(|mut resolved| {
                resolved.place = keyed(resolved.place, key.as_deref());
                (name.clone(), resolved)
            }));
        }
        join_session_closes(&closes);
        let mut collisions: Vec<SinkCollision> = Vec::new();
        for (index, (name, resolved)) in placed.iter().enumerate() {
            for (other, other_resolved) in &placed[index + 1..] {
                if other == name {
                    continue;
                }
                if one_destination(&resolved.place, &other_resolved.place) {
                    let label = place_label(&resolved.place);
                    collisions.push(((name.clone(), other.clone()), label, None));
                } else if resolved.spells_into_one_table(other_resolved) {
                    let tables = (spelled_table(resolved), spelled_table(other_resolved));
                    let label = place_label(&resolved.place);
                    collisions.push(((name.clone(), other.clone()), label, Some(tables)));
                }
            }
        }
        collisions
    }))
}

/// `resolved`'s table as its source spells it, and its planned table as the warehouse shows it.
fn spelled_table(resolved: &ResolvedDestination) -> SpelledTable {
    let planned = resolved.place.to_string();
    let spelled = match (&resolved.spelled, &resolved.place) {
        (Some(spelled), _) => spelled.clone(),
        (None, DestinationPlace::Warehouse { table, .. }) => table.table.clone(),
        (None, DestinationPlace::Files { .. }) => planned.clone(),
    };
    (spelled, planned)
}

/// `place` with its warehouse connection compared under `key`, when the sink has one.
fn keyed(place: DestinationPlace, key: Option<&str>) -> DestinationPlace {
    match (place, key) {
        (
            DestinationPlace::Warehouse {
                warehouse, table, ..
            },
            Some(key),
        ) => DestinationPlace::Warehouse {
            connection: key.to_owned(),
            warehouse,
            table,
        },
        (place, _) => place,
    }
}
