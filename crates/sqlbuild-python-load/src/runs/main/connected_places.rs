//! Where a SQLLoad project's tables load, as its targets' connections show it.

use std::collections::BTreeMap;

use sqlload::adapters::session::models::SessionConnection;
use sqlload::loader::main::connect_targets::connect_targets;
use sqlload::loader::main::connected_destinations::connected_destinations;
use sqlload::loader::models::DestinationPlace;
use sqlload::project::main::parse_python_project::parse_python_project;

use crate::runs::_helpers::stack::on_load_stack;

/// The place each table of the project `text` loads into through `sessions`, an existing table its target lists under the source's own spelling included, as the load would move into it; reads no source, so it runs before a source's tables exist.
pub fn connected_places(
    text: &str,
    sessions: BTreeMap<String, SessionConnection>,
) -> Result<Vec<DestinationPlace>, String> {
    let project = parse_python_project(text, &|_| None, (&[], sessions))
        .map_err(|error| error.to_string())?;
    on_load_stack(|| async {
        let destinations = connect_targets(&project)
            .await
            .map_err(|error| error.to_string())?;
        let found = connected_destinations(&project, &destinations).await?;
        Ok(found.into_iter().map(|resolved| resolved.place).collect())
    })
}
