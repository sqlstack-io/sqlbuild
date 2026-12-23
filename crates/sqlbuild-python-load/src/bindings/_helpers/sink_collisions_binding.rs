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

/// One sink as Python passes it: its name and connection key, SQLLoad project and sessions.
type SinkFromPython<'py> = ((String, Option<String>), String, Bound<'py, PyDict>);

/// One sink's name and connection key, SQLLoad project and session connections.
type SinkRequest = (
    (String, Option<String>),
    String,
    BTreeMap<String, SessionConnection>,
);

/// Each pair of `sinks` (each its name and the key its places' connection is compared under, such as a DuckDB file's path, else its connection's name; its SQLLoad project; its sessions) whose tables load into one destination once their connections resolve them, or could whichever loads first, as a load moves into an existing table its source spelling matches (`DailyOrders` into `dailyorders`), as `(first, second, destination)` in `sinks`' order, with the GIL released while it connects; a sink whose project can't connect is left to fail when it delivers. Every sink of a build delivers on its one target, so places alone are compared, as compile compares one target's sinks.
#[pyfunction]
#[pyo3(signature = (*, sinks))]
pub(crate) fn sqlload_sink_collisions(
    sinks: Vec<SinkFromPython<'_>>,
) -> PyResult<Vec<(String, String, String)>> {
    let Some((_, _, first)) = sinks.first() else {
        return Ok(Vec::new());
    };
    let py = first.py();
    let mut requests: Vec<SinkRequest> = Vec::new();
    for (sink, project, sessions) in &sinks {
        requests.push((
            sink.clone(),
            project.clone(),
            session_connections(sessions)?,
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
        let mut collisions: Vec<(String, String, String)> = Vec::new();
        for (index, (name, resolved)) in placed.iter().enumerate() {
            for (other, other_resolved) in &placed[index + 1..] {
                let label = if one_destination(&resolved.place, &other_resolved.place) {
                    Some(place_label(&resolved.place))
                } else {
                    resolved.spells_into_one_table(other_resolved).then(|| {
                        let (first, second) = (&resolved.place, &other_resolved.place);
                        format!("{} or {}", place_label(first), place_label(second))
                    })
                };
                if let Some(label) = label.filter(|_| other != name) {
                    collisions.push((name.clone(), other.clone(), label));
                }
            }
        }
        collisions
    }))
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
