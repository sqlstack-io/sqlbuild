//! Where a rerun of a job group runs each failed singular audit it selects: in the members that ran it, as the past run recorded them. The plan preview and the launch both place audits here, so they place and refuse alike.

use std::collections::{BTreeMap, BTreeSet};

use crate::runs::types::PastRuns;

/// Each of `audits` that a run in `past` failed, with the members of `group` that ran it there. Refused, with the way out on the run page and on the command line, when the run records no member that ran it or none of those is still in the group: the rerun can't place it, and leaving it out silently would hide it.
pub fn place_member_audits<'a>(
    audits: impl IntoIterator<Item = &'a String>,
    (group, members): (&str, &[String]),
    past: &PastRuns,
) -> Result<BTreeMap<String, BTreeSet<String>>, String> {
    let mut placed: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for audit in audits {
        for (written, run) in past.iter().filter(|(_, run)| run.failed.contains(audit)) {
            let ran: Vec<&String> = run.audit_jobs.get(audit).into_iter().flatten().collect();
            if ran.is_empty() {
                return Err(format!(
                    "run {written} records no member of {group} that ran {audit}, so a rerun of {group} can't run it; {}",
                    way_out(audit)
                ));
            }
            let kept: BTreeSet<String> = ran
                .iter()
                .filter(|job| members.contains(job))
                .map(|job| (*job).clone())
                .collect();
            if kept.is_empty() {
                let jobs: Vec<&str> = ran.iter().map(|job| job.as_str()).collect();
                let are: &str = if jobs.len() == 1 { "is" } else { "are" };
                return Err(format!(
                    "{audit} ran in {}, which {are} no longer in {group}, so a rerun of {group} can't run it; {}",
                    jobs.join(" and "),
                    way_out(audit)
                ));
            }
            placed.entry(audit.clone()).or_default().extend(kept);
        }
    }
    Ok(placed)
}

/// How to rerun `audit` without the group, on the run page or the command line.
fn way_out(audit: &str) -> String {
    format!(
        "rerun it on its own with 'Rerun the failed audit only', or leave it out with --exclude {audit}"
    )
}
