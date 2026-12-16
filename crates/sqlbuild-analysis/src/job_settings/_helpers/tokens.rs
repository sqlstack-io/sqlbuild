//! The jobs one selector token names.

use std::collections::BTreeMap;

use sqlbuild_core::text::main::glob_match::glob_match;

use crate::graph::constants::PATTERN_CHARACTERS;

use crate::job_settings::main::in_job_folder::in_job_folder;
use crate::job_settings::models::DeclaredRun;
use sqlbuild_selector_syntax::selector::constants::{
    INTERSECTION_SEPARATOR, JOB_GROUP_KIND, JOB_KIND, JOBPATH_KIND, NAME_KIND,
};
use sqlbuild_selector_syntax::selector::main::parse_selector::parse_selector;
use sqlbuild_selector_syntax::selector::models::ParsedSelector;

/// The jobs one selector token names, by name, `job:` pattern, group or `jobpath:` folder, each once.
#[must_use]
pub(crate) fn token_jobs(token: &str, declared: &BTreeMap<String, DeclaredRun>) -> Vec<String> {
    let mut jobs: Vec<String> = Vec::new();
    for part in token.split(INTERSECTION_SEPARATOR) {
        let Ok(ParsedSelector::Kind { kind, value, .. }) = parse_selector(part) else {
            continue;
        };
        let named: Vec<String> = if kind == JOBPATH_KIND {
            declared
                .iter()
                .filter(|(_, run)| {
                    matches!(run, DeclaredRun::Job { file: Some(file), .. } if in_job_folder(file, &value))
                })
                .map(|(name, _)| name.clone())
                .collect()
        } else if [JOB_KIND, JOB_GROUP_KIND, NAME_KIND].contains(&kind.as_str()) {
            let pattern: bool = kind != NAME_KIND && value.contains(PATTERN_CHARACTERS);
            declared
                .iter()
                .filter(|(name, _)| **name == value || (pattern && glob_match(name, &value)))
                .flat_map(|(name, run)| match run {
                    DeclaredRun::Job { .. } if kind != JOB_GROUP_KIND => vec![name.clone()],
                    DeclaredRun::JobGroup { members } if kind != JOB_KIND => members.clone(),
                    _ => Vec::new(),
                })
                .collect()
        } else {
            continue;
        };
        for job in named {
            if !jobs.contains(&job) {
                jobs.push(job);
            }
        }
    }
    jobs
}
