//! The job group a `sqb lineage` request names, through a `job_group:` target or `--within`.

use sqlbuild_selector_syntax::selector::constants::{JOB_GROUP_KIND, JOB_KIND};

use crate::lineage_command::constants::KIND_SEPARATOR;
use crate::lineage_command::errors::LineageError;
use crate::lineage_command::models::GroupLineageTarget;

/// `target`'s name when it carries the `kind:` prefix.
fn named<'a>(target: &'a str, kind: &str) -> Option<&'a str> {
    target
        .strip_prefix(kind)
        .and_then(|rest| rest.strip_prefix(KIND_SEPARATOR))
}

/// The group, member or bare `job:` name the targets and `--within` name, or `None` for relation lineage.
pub fn group_lineage_target(
    targets: &[String],
    within: Option<&str>,
) -> Result<Option<GroupLineageTarget>, LineageError> {
    if let Some(within) = within {
        let Some(group) = named(within, JOB_GROUP_KIND) else {
            return Err(LineageError::new(
                "C311",
                &format!("--within takes job_group:<group>, not '{within}'"),
            ));
        };
        let [target] = targets else {
            return Err(LineageError::new(
                "C312",
                "--within takes exactly one job:<member> target",
            ));
        };
        let Some(member) = named(target, JOB_KIND) else {
            return Err(LineageError::new(
                "C312",
                &format!("--within takes a job:<member> target, not '{target}'"),
            ));
        };
        return Ok(Some(GroupLineageTarget::Group {
            group: group.to_owned(),
            member: Some(member.to_owned()),
        }));
    }
    if let Some(group) = targets
        .iter()
        .find_map(|target| named(target, JOB_GROUP_KIND))
    {
        if targets.len() > 1 {
            return Err(LineageError::new(
                "C313",
                "job group lineage takes one job_group:<group> target",
            ));
        }
        return Ok(Some(GroupLineageTarget::Group {
            group: group.to_owned(),
            member: None,
        }));
    }
    Ok(match targets {
        [target] => named(target, JOB_KIND).map(|job| GroupLineageTarget::Job(job.to_owned())),
        _ => None,
    })
}
