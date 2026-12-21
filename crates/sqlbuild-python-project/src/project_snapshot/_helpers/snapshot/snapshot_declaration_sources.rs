//! The source of each published job, group and trigger declaration, which the job and trigger pages show.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use dagnet_discovery::definition_locations::main::function_lines::function_lines;
use dagnet_server::declarations::models::{DeclarationSource, PublishedDeclarations};
use pyo3::prelude::PyResult;
use sqlbuild_discovery::orchestration_files::models::OrchestrationInventory;
use sqlbuild_orchestration::declarations::models::TriggerDeclaration;

/// Lines `first` to `last` of `text`, 1-based and inclusive.
fn lines(text: &str, (first, last): (usize, usize)) -> String {
    text.lines()
        .skip(first.saturating_sub(1))
        .take((last + 1).saturating_sub(first))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The declaration written on lines `first` to `last` of `path`, whose contents are `text`.
fn source(path: &str, text: &str, (first, last): (usize, usize)) -> DeclarationSource {
    DeclarationSource {
        source_file: path.to_owned(),
        line: u32::try_from(first).unwrap_or(u32::MAX),
        code: lines(text, (first, last)),
    }
}

/// Each published job's and group's file, schedule's table and sensor's decorated function.
pub(crate) fn declaration_sources(
    (project_dir, python_version): (&Path, (u8, u8)),
    inventory: &OrchestrationInventory,
    (jobs, triggers): (BTreeSet<&str>, &BTreeMap<String, TriggerDeclaration>),
) -> PyResult<PublishedDeclarations> {
    let mut document = PublishedDeclarations::default();
    let runs = inventory
        .jobs
        .iter()
        .map(|(path, job)| (path, &job.run))
        .chain(
            inventory
                .groups
                .iter()
                .map(|(path, group)| (path, &group.run)),
        );
    for (path, run) in runs {
        let name: &str = &run.name.value;
        if !jobs.contains(name) {
            continue;
        }
        let text: String = std::fs::read_to_string(project_dir.join(path))?;
        if let (Some(schedule), Some(TriggerDeclaration::Schedule(_))) =
            (&run.schedule, triggers.get(name))
        {
            let schedule = source(path, &text, schedule.lines);
            document.triggers.insert(name.to_owned(), schedule);
        }
        let file = source(path, &text, (1, text.lines().count()));
        document.jobs.insert(name.to_owned(), file);
    }
    for (name, trigger) in triggers {
        let TriggerDeclaration::Sensor(sensor) = trigger else {
            continue;
        };
        let Some(site) = &sensor.declared_at else {
            continue;
        };
        let text: String = std::fs::read_to_string(project_dir.join(&site.path))?;
        if let Some(written) = function_lines(&text, &sensor.function, python_version) {
            document
                .triggers
                .insert(name.clone(), source(&site.path, &text, written));
        }
    }
    Ok(document)
}
