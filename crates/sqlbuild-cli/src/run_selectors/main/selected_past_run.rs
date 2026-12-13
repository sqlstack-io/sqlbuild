//! The one past run a command selects from, whose settings it starts from.

use std::collections::BTreeSet;

use sqlbuild_orchestration::runs::models::PastRunResults;
use sqlbuild_orchestration::runs::types::PastRuns;

/// The one past run the `typed` run IDs a command selects from name in `past`, if any; naming two different runs is refused, naming both.
pub fn selected_past_run<'a>(
    typed: &BTreeSet<String>,
    past: &'a PastRuns,
) -> Result<Option<&'a PastRunResults>, String> {
    let mut selected: Option<(&String, &PastRunResults)> = None;
    for id in typed {
        let Some(run) = past.get(id) else {
            continue;
        };
        match selected {
            None => selected = Some((id, run)),
            Some((first_id, first)) if first.run_id != run.run_id => {
                return Err(format!(
                    "a command starts from one past run's settings, but this one selects from runs {first_id} and {id}; select from one run, or name the other run's nodes"
                ));
            }
            Some(_) => {}
        }
    }
    Ok(selected.map(|(_, run)| run))
}
